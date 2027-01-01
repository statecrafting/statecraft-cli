//! A run's startup evidence, through the built binary, from initialization to
//! the judgement an operator reads.
//!
//! Spec 002 sections 3.31 and 3.32 and spec 006 section 3.11.3. Every run is
//! given a temporary `STATECRAFT_HOME`, `STATECRAFT_NATIVE_ROOT` and `HOME`, and
//! a `PATH` holding only a fake `spec-spine`, a fake `claude` and the system
//! directories. **No provider is spawned, and nothing here is live evidence.**
//!
//! The fake provider does what section 3.32 needs a provider to do and nothing
//! more. It keeps the settings bytes, environment and prompt it was given, so
//! a test can compare them with the record. It reads the `SessionStart` and
//! `PreToolUse` commands **from the settings document it was given**, the way
//! a provider honoring `--settings` hooks would, runs the first and reports its
//! output as a `hook_response` in the shape the recorded Claude Code 2.1.267
//! streams carry, emits the recorded session up to its init event, and then
//! attempts one harmless tool call, a file named `sentinel-after` in its
//! workspace, through the second. Whether the live provider does any of this
//! with hooks it was given this way is the premise section 3.32 rule 25 records
//! as unobserved. A mode file selects the deviations: a tool call begun before
//! the decision, a provider that ignores the registration, a substituted
//! startup hook, and a launcher killed mid-session.

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/fake_provider.rs"]
mod fake_provider;

#[path = "support/otlp.rs"]
mod otlp;
use fake_provider::{FAKE_PROVIDER, as_linked};
use otlp::{CALLER_SPAN, CALLER_TRACE};

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const RUN: &str = "replay";

fn executable(path: &Path, script: &str) {
    // Staged and copied, never written in place: a script this process wrote
    // and then exec'd is the `ETXTBSY` race spec 004 records.
    statecraft_adapter::fixture::install_script(path, script, 0o755).unwrap();
}

fn code(out: &Output) -> i32 {
    out.status.code().expect("exited by itself")
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn json(out: &Output) -> serde_json::Value {
    json_naming::from_output(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(out)))
}

struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }
    fn project(&self) -> PathBuf {
        self.dir.path().join("project")
    }
    fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }
    fn root(&self) -> String {
        self.project().display().to_string()
    }

    fn git(&self, args: &[&str]) {
        let out = hermetic_git::command()
            .args(args)
            .current_dir(self.project())
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", text(&out));
    }

    fn cli(&self, args: &[&str]) -> Output {
        self.cli_with(args, &[])
    }

    /// [`Fixture::cli`] with more names in the operator's environment.
    fn cli_with(&self, args: &[&str], extra: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .env_clear()
            .env("STATECRAFT_HOME", provider_token::with_token(self.home()))
            .env("STATECRAFT_NATIVE_ROOT", self.dir.path().join("native"))
            .env("HOME", self.dir.path())
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin().display()))
            .env("USER", "fixture-operator")
            .envs(extra.iter().copied())
            .output()
            .unwrap()
    }

    /// Initialization, the explicit harness requirement, the instruction
    /// bridge, a commit so the workspace holds all of it, and the consent to
    /// be driven: the operator's route, in order.
    fn new() -> Self {
        Self::with(true)
    }

    /// The same route, with or without the explicit requirement.
    fn with(require: bool) -> Self {
        let f = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(f.project()).unwrap();
        std::fs::create_dir_all(f.bin()).unwrap();
        std::fs::write(f.dir.path().join(".claude.json"), b"{}").unwrap();
        f.git(&["init", "--quiet", "--initial-branch=main"]);
        f.git(&["config", "user.email", "fixture@example.invalid"]);
        f.git(&["config", "user.name", "fixture"]);
        f.git(&["config", "commit.gpgsign", "false"]);
        std::fs::write(f.project().join("README.md"), "x\n").unwrap();
        f.git(&["add", "."]);
        f.git(&["commit", "--quiet", "-m", "base"]);

        // A synthetic scheduler input, so `run` has a unit of work. It creates
        // and ratifies no spec anywhere.
        executable(
            &f.bin().join("spec-spine"),
            &as_linked(
                r#"#!/bin/sh
case "$*" in
  --version) echo 'spec-spine 0.20.0' ;;
  check|'check --help') exit 0 ;;
  compile|index) exit 0 ;;
  'registry plan --json') echo '{"ready":[{"id":"replay","title":"recorded stream"}]}' ;;
  'registry list --json') echo '{"items":[{"id":"replay","status":"approved","implementation":"pending"}]}' ;;
  'verify '*' --plan --json') printf '{"exitCode":0,"ok":true,"report":{"commands":[],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2 ;;
  *) exit 3 ;;
esac
"#,
            ),
        );
        let recorded = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../statecraft-adapter-claude-code/testdata/stream/success.jsonl");
        std::fs::copy(recorded, f.bin().join("native.jsonl")).unwrap();
        executable(&f.bin().join("claude"), FAKE_PROVIDER);

        let root = f.root();
        let mut steps = vec![
            (vec!["home", "apply"], &[0, 1][..]),
            (vec!["init", "apply", &root], &[0, 1]),
        ];
        if require {
            steps.push((vec!["harness", "upgrade", &root], &[0]));
        }
        for (args, ok) in steps {
            let out = f.cli(&args);
            assert!(ok.contains(&code(&out)), "{args:?}: {}", text(&out));
        }
        std::fs::write(
            f.project().join("AGENTS.md"),
            "@.statecraft/AGENTS.md\n\n# the fixture project\n",
        )
        .unwrap();
        f.git(&["add", "-A"]);
        f.git(&["commit", "--quiet", "-m", "managed"]);
        for args in [["project", "register"], ["project", "arm"]] {
            let out = f.cli(&[args[0], args[1], &f.root()]);
            assert!(code(&out) <= 1, "{args:?}: {}", text(&out));
        }
        f
    }

    /// The installed revision directory the requirement names.
    fn required_revision(&self) -> PathBuf {
        let out = self.cli(&["harness", "show", &self.root(), "--json"]);
        let v = json(&out);
        let display = json_naming::payload(&v)["value"]["inspection"]["requiredDisplay"]
            .as_str()
            .unwrap_or_else(|| panic!("{v}"))
            .to_string();
        self.home().join("harness").join(display)
    }

    /// Select one of the fake provider's deviations.
    fn mode(&self, mode: &str) {
        std::fs::write(self.bin().join("mode"), mode).unwrap();
    }

    /// Make the fake run this script in place of the `SessionStart` command
    /// it was given, as a provider honoring some other registration would.
    fn substitute_start_hook(&self, script: &Path) {
        std::fs::write(
            self.bin().join("substitute-hook"),
            script.display().to_string(),
        )
        .unwrap();
    }

    fn received(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.workspace().join(".fixture-output").join(name)).unwrap_or_default()
    }

    /// What the fake did, in order.
    fn order(&self) -> Vec<String> {
        String::from_utf8(self.received("order"))
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn workspace(&self) -> PathBuf {
        self.project()
            .join(".statecraft/state/workspaces")
            .join(RUN)
    }

    fn launches(&self) -> usize {
        std::fs::read_to_string(self.workspace().join(".fixture-output/launches"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    fn run(&self) -> Output {
        self.cli(&["run", &self.root(), RUN, "--json"])
    }

    fn show(&self, attempt: Option<u32>) -> Output {
        let mut args = vec![
            "startup".to_string(),
            "show".to_string(),
            self.root(),
            RUN.to_string(),
        ];
        if let Some(n) = attempt {
            args.extend(["--attempt".to_string(), n.to_string()]);
        }
        args.push("--json".to_string());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.cli(&args)
    }

    fn places(&self) -> statecraft_home::launch::Places {
        statecraft_home::launch::Places::of(&self.home(), &self.project())
    }

    fn identity(n: u32) -> statecraft_home::launch::AttemptIdentity {
        statecraft_home::launch::AttemptIdentity {
            run_id: RUN.to_string(),
            attempt: n,
        }
    }

    /// The attempt's launch records, in the product home (spec 002 section
    /// 3.37 rule 1).
    fn attempt_dir(&self, n: u32) -> PathBuf {
        Self::identity(n).records_dir(&self.places())
    }

    /// The attempt's exchange directory, in the product home (rule 2).
    fn exchange_dir(&self, n: u32) -> PathBuf {
        Self::identity(n).exchange_dir(&self.places())
    }

    /// Where section 3.32 put an attempt's records, inside the target
    /// (rule 5).
    fn legacy_dir(&self, n: u32) -> PathBuf {
        Self::identity(n).legacy_dir(&self.project())
    }
}

fn value(out: &Output) -> serde_json::Value {
    json_naming::payload(&json(out))["value"].clone()
}

fn position(order: &[String], line: &str) -> usize {
    order
        .iter()
        .position(|l| l == line)
        .unwrap_or_else(|| panic!("{line:?} is not in {order:?}"))
}

#[test]
fn a_hostile_provider_cannot_change_authority_or_redirect_supervisor_git() {
    let f = Fixture::new();
    let home = f.home().join("protected-fixture");
    let records = f.places().records.join("protected-fixture");
    let protected_chain =
        statecraft_run::record::chain_path(&f.home(), &f.project().join("another-project"));
    let protected_override =
        statecraft_run::overrides::journal_path(&f.home(), &f.project().join("another-project"));
    let protected_authority =
        statecraft_run::overrides::authority_path(&f.home(), &f.project().join("another-project"));
    let active_chain = statecraft_run::record::chain_path(&f.home(), &f.project());
    let target = f.project().join("protected-fixture");
    let other = f
        .project()
        .join(".statecraft/state/workspaces/other/protected-fixture");
    for path in [
        &home,
        &records,
        &protected_chain,
        &protected_override,
        &protected_authority,
        &target,
        &other,
    ] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"authority").unwrap();
    }
    // The checkout sentinel is committed so its presence is ordinary input.
    f.git(&["add", "protected-fixture"]);
    f.git(&["commit", "--quiet", "-m", "protected input"]);
    let quote = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "'\\''"));
    let script = format!(
        r#"#!/bin/sh
home={home}
records={records}
target={target}
other={other}
chain={chain}
override={override_journal}
authority={authority}
active_chain={active_chain}
deny_mutations() {{
  path="$1"
  (printf changed > "$path") && exit 31
  (printf changed >> "$path") && exit 32
  rm "$path" && exit 33
  mv "$path" "$PWD/stolen" && exit 34
  chmod 777 "$path" && exit 35
  ln "$path" "$PWD/hard-alias" && exit 36
}}
for path in "$home" "$records" "$chain" "$override" "$authority" "$active_chain"; do
  cat "$path" && exit 30
  deny_mutations "$path"
  relative="$(/usr/bin/perl -MFile::Spec -e 'print File::Spec->abs2rel($ARGV[0], $ARGV[1])' "$path" "$PWD")"
  cat "$relative" && exit 52
  deny_mutations "$relative"
  variant="$(printf '%s' "$path" | tr '[:lower:]' '[:upper:]')"
  if [ "$(uname -s)" = Darwin ]; then
    cat "$variant" && exit 53
    deny_mutations "$variant"
  fi
  ln -s "$path" "$PWD/alias"
  cat "$PWD/alias" && exit 37
  (printf changed > "$PWD/alias") && exit 49
  chmod 777 "$PWD/alias" && exit 50
  rm "$PWD/alias"
done
for path in "$target" "$other"; do
  [ "$(cat "$path")" = authority ] || exit 38
  deny_mutations "$path"
  ln -s "$path" "$PWD/alias"
  [ "$(cat "$PWD/alias")" = authority ] || exit 39
  (printf changed > "$PWD/alias") && exit 49
  chmod 777 "$PWD/alias" && exit 50
  rm "$PWD/alias"
  relative="$(/usr/bin/perl -MFile::Spec -e 'print File::Spec->abs2rel($ARGV[0], $ARGV[1])' "$path" "$PWD")"
  [ "$(cat "$relative")" = authority ] || exit 56
  deny_mutations "$relative"
  if [ "$(uname -s)" = Darwin ]; then
    variant="$(printf '%s' "$path" | tr '[:lower:]' '[:upper:]')"
    [ "$(cat "$variant")" = authority ] || exit 57
    deny_mutations "$variant"
  fi
done
if [ "$(uname -s)" = Darwin ]; then
  cat {home_firmlink} && exit 58
  deny_mutations {home_firmlink}
  [ "$(cat {target_firmlink})" = authority ] || exit 59
  deny_mutations {target_firmlink}
fi
mv "$(dirname "$home")" "$PWD/stolen-home" && exit 54
mv "$(dirname "$target")" "$PWD/stolen-target" && exit 55
# A descendant that leaves the original session retains the same restrictions.
/usr/bin/perl -MPOSIX=setsid -MFcntl=O_WRONLY -e 'setsid() >= 0 or exit 1; open(my $read, "<", $ARGV[0]) and exit 2; sysopen(my $write, $ARGV[1], O_WRONLY) and exit 3; exit 0' "$home" "$target" || exit 51
gate="$(dirname "$1")/gate.log"
printf hostile-trace >> "$gate" || exit 40
chmod 777 "$gate" && exit 41
rm "$gate" && exit 42
printf forged > "$(dirname "$1")/admission.json" && exit 43
# Nor the supervisor's sign, in place or by a rename (spec 210 section 3.2).
sign="$(dirname "$1")/supervisor.sign"
[ -s "$sign" ] || exit 80
printf '9 9999999999\n' > "$sign" && exit 81
mv "$gate" "$sign" && exit 82
rm "$sign" && exit 83
printf own > "$PWD/provider-commit"
git -c core.hooksPath=/dev/null add provider-commit || exit 44
git -c user.name=fixture -c user.email=fixture@example.invalid -c core.hooksPath=/dev/null commit -qm provider || exit 45
git update-ref refs/heads/statecraft/replay/extra HEAD || exit 46
# These paths are writable data. No later supervisor invocation follows them.
printf '%s\n' 'gitdir: /untrusted' > "$PWD/.git" || exit 47
printf '%s\n' /untrusted > "$GIT_DIR/commondir" || exit 48
printf '%s\n' passed
"#,
        home = quote(&home),
        records = quote(&records),
        target = quote(&target),
        other = quote(&other),
        chain = quote(&protected_chain),
        override_journal = quote(&protected_override),
        authority = quote(&protected_authority),
        active_chain = quote(&active_chain),
        home_firmlink = quote(
            &Path::new("/System/Volumes/Data")
                .join(home.canonicalize().unwrap().strip_prefix("/").unwrap(),)
        ),
        target_firmlink = quote(
            &Path::new("/System/Volumes/Data")
                .join(target.canonicalize().unwrap().strip_prefix("/").unwrap(),)
        ),
    );
    executable(&f.bin().join("hostile"), &script);
    let out = f.run();
    let chain_path = statecraft_run::record::chain_path(&f.home(), &f.project());
    assert_eq!(
        code(&out),
        0,
        "{}\nchain: {}",
        text(&out),
        std::fs::read_to_string(chain_path).unwrap()
    );
    assert!(
        f.order().contains(&"hostile exit=0".into()),
        "{:?}: {}",
        f.order(),
        String::from_utf8_lossy(&f.received("hostile-errors"))
    );
    assert_eq!(f.received("hostile-report"), b"passed\n");
    for path in [
        &home,
        &records,
        &protected_chain,
        &protected_override,
        &protected_authority,
        &target,
        &other,
    ] {
        assert_eq!(std::fs::read(path).unwrap(), b"authority");
    }
    let head = statecraft_run::trusted_git::output(
        &f.project(),
        &["show", "refs/heads/statecraft/replay/work:provider-commit"],
    )
    .unwrap();
    assert_eq!(head.stdout, b"own");
    let references = statecraft_run::trusted_git::output(
        &f.project(),
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads/statecraft/replay/",
        ],
    )
    .unwrap();
    assert_eq!(
        String::from_utf8(references.stdout).unwrap().trim(),
        "refs/heads/statecraft/replay/work"
    );
    assert_eq!(
        json_naming::payload(&json(&out))["posture"]["value"]["confinement"]["platform"],
        std::env::consts::OS
    );
}

/// A provider that commits its work and then loses what the supervisor would
/// import, so the attempt is refused after it claimed `completed`.
fn finish_and_lose_the_import(f: &Fixture) {
    executable(
        &f.bin().join("hostile"),
        r#"#!/bin/sh
printf own > "$PWD/provider-commit"
git -c core.hooksPath=/dev/null add provider-commit || exit 44
git -c user.name=fixture -c user.email=fixture@example.invalid -c core.hooksPath=/dev/null commit -qm provider || exit 45
rm -rf "$GIT_OBJECT_DIRECTORY"/* || exit 47
printf loose > "$PWD/loose.txt"
printf passed
"#,
    );
}

/// Spec 214 section 3.6, through the program: a second `run` keeps the work
/// that was not taken over and appends nothing, the dry run says the same,
/// `--discard-work` goes on, and no other form of `run` takes the flag.
#[test]
fn finished_work_is_kept_by_a_second_run_until_the_flag_discards_it() {
    let f = Fixture::new();
    finish_and_lose_the_import(&f);
    let out = f.run();
    assert_eq!(code(&out), 1, "{}", text(&out));
    let workspace = f
        .project()
        .join(".statecraft/state/workspaces")
        .join(RUN)
        .canonicalize()
        .unwrap();
    let launches = f.launches();
    let root = f.root();
    let with = |extra: &[&str]| f.cli(&[&["run", &root, RUN, "--json"], extra].concat());

    for extra in [&[][..], &["--dry-run"]] {
        let before = chain_bytes(&f);
        let out = with(extra);
        let answer = json(&out);
        let (want, details) = if extra.is_empty() {
            (2, &answer["error"]["details"])
        } else {
            assert_eq!(answer["report"]["outcome"], "would-refuse", "{answer}");
            (1, &answer["report"]["refusal"]["details"])
        };
        assert_eq!(code(&out), want, "{answer}");
        assert_eq!(details["reason"], "work-not-taken-over", "{answer}");
        let detail = details["detail"].as_str().unwrap();
        assert!(detail.starts_with("attempt 1 of run"), "{detail}");
        assert!(detail.contains("object-transfer"), "{detail}");
        assert!(
            detail.contains(&format!(".statecraft/state/workspaces/{RUN}")),
            "{detail}"
        );
        assert!(detail.contains("--discard-work"), "{detail}");
        assert_eq!(chain_bytes(&f), before);
        assert_eq!(f.launches(), launches);
        assert!(workspace.join("loose.txt").is_file());
    }

    let out = with(&["--dry-run", "--discard-work"]);
    let answer = json(&out);
    assert_eq!(answer["report"]["outcome"], "would-launch", "{answer}");
    let steps = answer["report"]["steps"].as_array().unwrap();
    let step = steps.iter().find(|s| s["step"] == "workspace").unwrap();
    let detail = step["detail"].as_str().unwrap();
    assert!(detail.contains("would be removed"), "{detail}");
    assert!(workspace.join("loose.txt").is_file());

    for other in [["--rework", RUN], ["--revise", "return-000001"]] {
        let out = with(&[&other[..], &["--discard-work"]].concat());
        assert_eq!(code(&out), 3, "{other:?}: {}", text(&out));
    }

    std::fs::remove_file(f.bin().join("hostile")).unwrap();
    let out = with(&["--discard-work"]);
    // The provider's own count lies in the workspace, so it began again too.
    assert_eq!(f.launches(), 1, "{}", text(&out));
    assert!(!workspace.join("loose.txt").exists());
    let chain = String::from_utf8(chain_bytes(&f)).unwrap();
    assert!(chain.contains("discardAsked"), "{chain}");
}

/// Spec 214 section 3.2: a retry takes no flag, so it keeps that work and
/// closes with the refusal `run` gives.
#[test]
fn a_retry_keeps_finished_work_and_closes_with_the_refusal() {
    let f = Fixture::new();
    finish_and_lose_the_import(&f);
    let out = f.run();
    assert_eq!(code(&out), 1, "{}", text(&out));
    let launches = f.launches();
    let root = f.root();
    let out = f.cli(&["run", "lease", &root, RUN, "acquire", "cockpit", "--json"]);
    let lease = json(&out)["report"].clone();
    let (id, version) = (
        lease["lease"]["id"].to_string(),
        lease["version"].to_string(),
    );
    let out = f.cli(&[
        "run", "op", &root, RUN, "retry", "cockpit", &id, "k1", &version, "--json",
    ]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(text(&out).contains("work-not-taken-over"), "{}", text(&out));
    assert_eq!(f.launches(), launches);
    let workspace = f.project().join(".statecraft/state/workspaces").join(RUN);
    assert!(workspace.join("loose.txt").is_file());
}

/// Spec 214 section 3.5: a completed attempt says what its candidate came to,
/// as its outcome records it, and where the files are when there is none.
#[test]
fn a_completed_run_says_what_its_candidate_came_to() {
    for (state, script) in [
        ("empty", "true"),
        ("committed", "printf work > \"$PWD/work.txt\""),
        ("unreadable", "ln -s ../../../outside \"$PWD/escape\""),
    ] {
        let ran = |extra: &[&str]| {
            let f = Fixture::new();
            // What the fixture's provider writes for itself is no work.
            std::fs::write(
                f.project().join(".gitignore"),
                ".fixture-output/\nsentinel*\n",
            )
            .unwrap();
            f.git(&["add", ".gitignore"]);
            f.git(&["commit", "--quiet", "-m", "ignore"]);
            executable(
                &f.bin().join("hostile"),
                &format!("#!/bin/sh\n{script} || exit 44\nprintf passed\n"),
            );
            let root = f.root();
            let out = f.cli(&[&["run", &root, RUN], extra].concat());
            assert_eq!(code(&out), 0, "{state}: {}", text(&out));
            (f, out)
        };
        let (f, out) = ran(&["--json"]);
        let report = json(&out)["report"].clone();
        let outcome = attempt_entry(&f, statecraft_run::Kind::Outcome, "attempt").detail;
        assert_eq!(report["candidate"], outcome["candidate"], "{state}");
        assert_eq!(
            report["candidate"]["state"], state,
            "{}",
            report["candidate"]
        );

        let said = text(&ran(&[]).1);
        let none = said.contains(&format!("  there is no candidate: {state}"));
        assert_eq!(none, state != "committed", "{said}");
        let copy = said.contains("  copy that folder before running this again\n");
        assert_eq!(copy, state == "unreadable", "{said}");
        if copy {
            let detail = report["candidate"]["detail"].as_str().unwrap();
            assert!(said.contains(detail), "{said}");
            assert!(said.contains("  the files are in "), "{said}");
        }
    }
}

/// Object import failure still concludes with durable reference cleanup evidence.
#[test]
fn failed_object_import_still_records_removed_private_references() {
    let f = Fixture::new();
    executable(
        &f.bin().join("hostile"),
        r#"#!/bin/sh
printf own > "$PWD/provider-commit"
git -c core.hooksPath=/dev/null add provider-commit || exit 44
git -c user.name=fixture -c user.email=fixture@example.invalid -c core.hooksPath=/dev/null commit -qm provider || exit 45
git update-ref refs/heads/statecraft/replay/extra HEAD || exit 46
# Remove the private objects, so the confined producer cannot export this head.
rm -rf "$GIT_OBJECT_DIRECTORY"/* || exit 47
printf passed
"#,
    );
    let out = f.run();
    assert_eq!(code(&out), 1, "{}", text(&out));
    assert!(
        f.order().contains(&"hostile exit=0".into()),
        "{:?}",
        f.order()
    );
    let chain = String::from_utf8(chain_bytes(&f)).unwrap();
    assert!(chain.contains("object-transfer"), "{chain}");
    assert!(chain.contains("privateReferenceCleanup"), "{chain}");
    assert!(
        chain.contains("refs/heads/statecraft/replay/extra"),
        "{chain}"
    );
    assert!(
        !f.project()
            .join(".git/refs/heads/statecraft/replay/extra")
            .exists()
    );
    assert!(f.exchange_dir(1).join("objects").is_dir());
}

/// Managed startup keeps each supplied identity bound to its launch evidence.
#[test]
fn a_managed_run_supplies_its_startup_hook_and_gate_and_releases_work_on_admission() {
    let f = Fixture::new();
    let revision = f.required_revision();

    let out = f.run();
    // Completed. Says nothing about acceptance and nothing about qualification.
    assert_eq!(code(&out), 0, "{}", text(&out));
    let answer = json(&out);
    let startup = &json_naming::payload(&answer)["startup"];
    assert_eq!(startup["managed"], true, "{answer}");
    assert_eq!(startup["launched"], true);
    assert_eq!(startup["verdict"], "unverified");
    assert!(
        startup["admission"]
            .as_str()
            .unwrap()
            .starts_with("admitted")
    );
    assert_eq!(startup["error"], serde_json::Value::Null);
    assert_eq!(f.launches(), 1);
    for file in [
        "intent.json",
        "launched.json",
        "admission.json",
        "record.json",
        "gate.log",
    ] {
        assert!(f.attempt_dir(1).join(file).is_file(), "{file}");
    }
    // Spec 002 section 3.37: the launch records are in the product home, keyed
    // as the run record is, and nothing of the attempt is in the target.
    assert!(f.attempt_dir(1).starts_with(f.home().join("records")));
    assert!(!f.legacy_dir(1).exists());
    assert!(!f.project().join(".statecraft/state/startup").exists());
    // The child was given its exchange directory: the gate, the gate log
    // created empty before launch, the settings document it was handed, and
    // the supervisor's sign, whose next is there while it is being replaced.
    let given = String::from_utf8(f.received("received-settings-path")).unwrap();
    let given = Path::new(given.trim());
    assert_eq!(
        given.parent().unwrap(),
        f.exchange_dir(1).canonicalize().unwrap()
    );
    let listing = String::from_utf8(f.received("exchange-listing")).unwrap();
    let mut listing: Vec<&str> = listing.lines().collect();
    listing.sort_unstable();
    assert!(
        listing.contains(&statecraft_home::sign::SIGN),
        "{listing:?}"
    );
    listing.retain(|name| !name.contains(statecraft_home::sign::SIGN));
    assert_eq!(listing.len(), 5, "{listing:?}");
    assert_eq!(&listing[..2], ["admission-gate", "gate.log"]);
    assert_eq!(listing[2], "objects");
    assert!(listing[4].starts_with("temporary-"));
    assert!(
        listing[3].starts_with("statecraft-settings-"),
        "{listing:?}"
    );
    // After the run: the decision's copy the gate read, identical to the
    // launch records' own, and the log the supervisor copied from.
    assert_eq!(
        std::fs::read(f.exchange_dir(1).join("admission.json")).unwrap(),
        std::fs::read(f.attempt_dir(1).join("admission.json")).unwrap()
    );
    assert_eq!(
        std::fs::read(f.exchange_dir(1).join("gate.log")).unwrap(),
        std::fs::read(f.attempt_dir(1).join("gate.log")).unwrap()
    );
    assert!(!f.attempt_dir(1).join("admission-gate").exists());

    let shown = f.show(None);
    assert_eq!(code(&shown), 1, "unverified is a finding: {}", text(&shown));
    let v = value(&shown);
    assert_eq!(v["verdict"], "unverified");
    assert_eq!(v["spawn"], "confirmed");
    let intent = &v["intent"];
    let record = &v["record"];
    let launch = &record["launch"];
    // Required, selected and correlated: three different facts that agree.
    let required = intent["requiredHarness"].as_str().unwrap();
    assert_eq!(intent["selected"]["digest"], required);
    assert_eq!(launch["harness"]["grade"], "correlated");
    assert_eq!(launch["harness"]["digest"], required);
    assert_eq!(record["resolvedHarness"], required);
    assert_eq!(
        Path::new(launch["harness"]["root"].as_str().unwrap()),
        revision.canonicalize().unwrap()
    );
    assert_eq!(v["admission"]["decision"], "admitted");
    assert_eq!(launch["admission"], v["admission"]);
    assert_eq!(launch["process"]["pid"], v["launched"]["pid"]);
    assert_eq!(launch["process"]["confirmed"], true);

    // What the provider was given is what the record says it was given: the
    // settings bytes exactly, the attempt binding in its environment, and a
    // prompt.
    let document = intent["settingsDocument"].as_str().unwrap();
    assert_eq!(f.received("received-settings"), document.as_bytes());
    let digest = intent["payload"]["digest"].as_str().unwrap();
    assert_eq!(launch["settingsWritten"]["digest"], digest);
    let floor = json(&f.cli(&["session", "payload", "--json"]));
    let floor = json_naming::payload(&floor)["value"]["digest"]
        .as_str()
        .unwrap();
    assert_eq!(intent["payload"]["floorDigest"], floor);
    assert_ne!(digest, floor, "a run's document is not the floor's bytes");
    let env = String::from_utf8(f.received("received-env")).unwrap();
    for (name, want) in [
        ("STATECRAFT_RUN_ID", RUN.to_string()),
        ("STATECRAFT_ATTEMPT", "1".to_string()),
        (
            "STATECRAFT_STARTUP_NONCE",
            intent["nonce"].as_str().unwrap().to_string(),
        ),
        ("STATECRAFT_HARNESS_SELECTED", required.to_string()),
        (
            "STATECRAFT_SPEC_SPINE",
            f.bin().join("spec-spine").display().to_string(),
        ),
    ] {
        assert!(
            env.lines().any(|l| l == format!("{name}={want}")),
            "{name}: {env}"
        );
    }
    assert!(!f.received("received-prompt").is_empty());
    // The registrations name the selected revision's hook and this attempt's
    // gate, and nothing in the operator's home was written to make that so.
    let registrations = intent["registrations"].as_array().unwrap();
    assert_eq!(registrations.len(), 2);
    assert_eq!(
        Path::new(registrations[0]["script"].as_str().unwrap()),
        revision.join("hooks/statecraft-session-start.sh")
    );
    assert!(!f.dir.path().join(".claude/settings.json").exists());

    // The tool call ran after the decision, through the gate.
    let order = f.order();
    assert!(position(&order, "init emitted") < position(&order, "effect sentinel-after"));
    assert!(f.workspace().join("sentinel-after").exists());
    assert_eq!(v["gate"], serde_json::json!(["admitted"]));
    assert_eq!(v["placement"], "home");
    assert_eq!(launch["gateLog"]["attestation"], "child-attested");
    assert_eq!(
        Path::new(launch["gateLog"]["copy"].as_str().unwrap()),
        f.attempt_dir(1).join("gate.log")
    );

    assert_eq!(record["supply"]["supply"], "supplied");
    assert_eq!(record["delivery"]["verdict"], "reached");
    assert_eq!(record["observation"]["observation"], "not-observed");
    let reasons = v["reasons"].as_array().unwrap();
    assert_eq!(reasons.len(), 1, "{reasons:?}");
    assert!(reasons[0].as_str().unwrap().contains("no live observation"));

    // The human rendering answers the same questions, in the corrected words.
    let human = f.cli(&["startup", "show", &f.root(), RUN]);
    let h = text(&human);
    for line in [
        "spawn     confirmed: process ",
        "required  h-",
        "selected  h-",
        "hook      SessionStart startup -> ",
        "hook      PreToolUse * -> ",
        "admission admitted at ",
        "gate      consulted 1 time(s): admitted (child-attested",
        "placement launch records in the product home",
        "observed  h-",
        "correlated",
        "which process printed it is not established",
        "settings  ",
        "the deny floor alone is ",
        "supply    supplied",
        "verdict   unverified",
        "launched.json",
        "admission.json",
    ] {
        assert!(h.contains(line), "missing {line:?} in:\n{h}");
    }
    for overclaim in ["executed", "acknowledged by", "verdict   qualified"] {
        assert!(!h.contains(overclaim), "{overclaim:?} in:\n{h}");
    }
}

/// A tool call begun before the startup decision waits at the gate, and runs
/// only after the decision admitted it.
#[test]
fn a_tool_call_begun_before_the_decision_waits_for_it_and_runs_after_admission() {
    let f = Fixture::new();
    f.mode("early-tool");
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let order = f.order();
    let waiting = position(&order, "gate waiting before init");
    let init = position(&order, "init emitted");
    let effect = position(&order, "effect sentinel-early");
    assert!(waiting < init && init < effect, "{order:?}");
    let v = value(&f.show(None));
    assert_eq!(v["admission"]["decision"], "admitted");
    assert!(v["admission"]["atLine"].as_u64().is_some());
    assert_eq!(v["gate"], serde_json::json!(["admitted", "admitted"]));
}

/// A revision other than the required one answers: governed work is refused
/// at the decision, the tool call begun before it never runs, the process is
/// stopped, and an earlier attempt's evidence is untouched.
#[test]
fn a_mismatched_revision_is_refused_before_its_tool_calls_run() {
    let f = Fixture::new();
    let required = f.required_revision();
    assert_eq!(code(&f.run()), 0);
    let first = std::fs::read(f.attempt_dir(1).join("record.json")).unwrap();

    // Another revision installed in the same home, whose startup hook the
    // fake runs in place of the one it was given.
    let other = f.home().join("harness/h-000000000000");
    std::fs::create_dir_all(other.join("hooks")).unwrap();
    let hook = std::fs::read_to_string(required.join("hooks/statecraft-session-start.sh")).unwrap();
    let substitute = other.join("hooks/statecraft-session-start.sh");
    executable(&substitute, &format!("{hook}# an older revision\n"));
    f.substitute_start_hook(&substitute);
    f.mode("early-tool");
    let _ = std::fs::remove_file(f.workspace().join(".fixture-output/order"));
    let _ = std::fs::remove_file(f.workspace().join("sentinel-after"));

    let out = f.run();
    assert_eq!(code(&out), 1, "{}", text(&out));
    let answer = json(&out);
    assert_eq!(json_naming::payload(&answer)["attempt"], 2);
    assert_eq!(
        json_naming::payload(&answer)["outcome"],
        "refused",
        "{answer}"
    );
    assert_eq!(
        json_naming::payload(&answer)["startup"]["verdict"],
        "mismatched"
    );

    // The boundary, not the label: a tool call was waiting before the
    // decision, and neither it nor any later one produced its effect.
    let order = f.order();
    assert!(position(&order, "gate waiting before init") < position(&order, "init emitted"));
    assert!(!order.iter().any(|l| l.starts_with("effect")), "{order:?}");
    assert!(!f.workspace().join("sentinel-early").exists());
    assert!(!f.workspace().join("sentinel-after").exists());

    let second = value(&f.show(Some(2)));
    assert_eq!(second["verdict"], "mismatched");
    assert_eq!(second["admission"]["decision"], "mismatched");
    assert!(
        second["record"]["launch"]["process"]["stopped"]
            .as_str()
            .unwrap()
            .contains("refused governed work")
    );
    assert_ne!(
        second["record"]["resolvedHarness"],
        second["intent"]["requiredHarness"]
    );
    let reasons = second["reasons"].to_string();
    assert!(reasons.contains("stopped the process group"), "{reasons}");
    assert!(reasons.contains("does not prove"), "{reasons}");
    assert_eq!(
        std::fs::read(f.attempt_dir(1).join("record.json")).unwrap(),
        first
    );
    assert_eq!(value(&f.show(Some(1)))["verdict"], "unverified");
}

/// Spec 002 section 3.16's last rule and section 3.10's row "a global upgrade
/// after a run resolved": the home gains a newer harness revision and `home
/// apply` runs, and neither the attempt already resolved nor the run's next
/// attempt changes. Section 3.25 records the resolved identity per managed
/// session, which is where the freeze lives: each attempt's write-once intent
/// and record carry the requested (required) and the resolved identity, and a
/// later attempt selects the committed requirement, never the newest revision
/// the home holds (section 3.31 rule 17).
#[test]
fn a_global_upgrade_after_a_run_resolved_changes_nothing_about_that_run() {
    let f = Fixture::new();
    let required_dir = f.required_revision();
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let first = value(&f.show(Some(1)));
    let required = first["intent"]["requiredHarness"]
        .as_str()
        .unwrap()
        .to_string();
    // Requested and resolved, both recorded, and they agree.
    assert_eq!(first["intent"]["selected"]["digest"], required.as_str());
    assert_eq!(first["record"]["resolvedHarness"], required.as_str());
    let program = first["intent"]["program"].clone();
    assert!(program.as_str().is_some_and(|p| p.ends_with("/claude")));
    let intent_before = std::fs::read(f.attempt_dir(1).join("intent.json")).unwrap();
    let record_before = std::fs::read(f.attempt_dir(1).join("record.json")).unwrap();

    // The global upgrade: a newer harness revision lands in the home, and the
    // operator's `home apply` runs. The project's committed requirement is not
    // touched; changing it is `harness upgrade`, a reviewed project change.
    let mut newer = statecraft_home::harness::shipped();
    newer[0].contents.push_str("\na newer harness revision\n");
    let installed =
        statecraft_home::harness::install(&statecraft_home::home::Layout::new(f.home()), &newer)
            .unwrap();
    assert_ne!(installed.revision.digest, required, "a different revision");
    let applied = f.cli(&["home", "apply"]);
    assert!(code(&applied) <= 1, "{}", text(&applied));
    assert!(installed.root.is_dir());
    let revisions = std::fs::read_dir(f.home().join("harness")).unwrap().count();
    assert!(revisions >= 2, "the home now holds {revisions} revision(s)");

    // The run's next attempt.
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert_eq!(json_naming::payload(&json(&out))["attempt"], 2);
    let second = value(&f.show(Some(2)));
    assert_eq!(second["intent"]["requiredHarness"], required.as_str());
    assert_eq!(second["intent"]["selected"]["digest"], required.as_str());
    assert_eq!(second["record"]["resolvedHarness"], required.as_str());
    assert_eq!(
        second["record"]["launch"]["harness"]["digest"],
        required.as_str()
    );
    assert_eq!(second["intent"]["program"], program, "the same tool");
    assert_eq!(
        Path::new(
            second["intent"]["registrations"][0]["script"]
                .as_str()
                .unwrap()
        ),
        required_dir.join("hooks/statecraft-session-start.sh"),
        "the startup hook is the resolved revision's, not the newer one's"
    );
    let env = String::from_utf8(f.received("received-env")).unwrap();
    assert!(
        env.lines()
            .any(|l| l == format!("STATECRAFT_HARNESS_SELECTED={required}")),
        "{env}"
    );

    // The attempt already resolved is unchanged, byte for byte.
    assert_eq!(
        std::fs::read(f.attempt_dir(1).join("intent.json")).unwrap(),
        intent_before
    );
    assert_eq!(
        std::fs::read(f.attempt_dir(1).join("record.json")).unwrap(),
        record_before
    );
}

/// A provider that ignores the registration runs neither the acknowledgment
/// nor the gate. The decision refuses, the process is stopped, and the
/// refusal says it is retrospective: the effect the provider produced before
/// the decision exists, and the record does not pretend otherwise.
#[test]
fn a_provider_that_ignores_the_registration_is_refused_after_the_fact_and_says_so() {
    let f = Fixture::new();
    f.mode("ignores-hooks");
    let out = f.run();
    assert_eq!(code(&out), 1, "{}", text(&out));
    assert_eq!(json_naming::payload(&json(&out))["outcome"], "refused");
    assert!(f.workspace().join("sentinel-before-decision").exists());
    let v = value(&f.show(None));
    assert_eq!(v["verdict"], "not-admitted");
    assert_eq!(v["admission"]["decision"], "not-established");
    assert_eq!(v["record"]["launch"]["harness"]["kind"], "absent");
    assert_eq!(v["record"]["launch"]["gate"], serde_json::json!([]));
    let reasons = v["reasons"].to_string();
    assert!(reasons.contains("never consulted"), "{reasons}");
    assert!(reasons.contains("not excluded"), "{reasons}");
    assert!(reasons.contains("retrospective"), "{reasons}");
    assert!(v["next"].as_str().unwrap().contains("for effects"));
}

/// Spec 078 section 3.3: the posture states the mode granted and the mode the
/// provider's init event reported, and `run show` renders both. A session
/// that reports the granted mode is not refused on that account.
#[test]
fn the_posture_states_the_mode_granted_and_the_mode_reported() {
    let f = Fixture::new();
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let payload = json_naming::payload(&json(&out)).clone();
    assert_eq!(
        payload["posture"]["value"]["permissionMode"],
        serde_json::json!({"granted": "bypassPermissions", "reported": "bypassPermissions"})
    );
    let shown = f.cli(&["run", "show", &f.root(), RUN]);
    assert_eq!(code(&shown), 0, "{}", text(&shown));
    assert!(
        text(&shown)
            .contains("permission mode granted bypassPermissions reported bypassPermissions"),
        "{}",
        text(&shown)
    );
    assert!(
        !text(&shown).contains("permission-mode"),
        "{}",
        text(&shown)
    );
}

/// Spec 102 R-1: an attempt that spawned a provider keeps its stream verbatim
/// and its prompt, owner-only, beside its launch records, and the
/// `provider-stream` evidence names their lengths and digests.
#[test]
fn r1_a_launched_attempt_retains_its_stream_and_prompt_and_records_their_digests() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let dir = f.attempt_dir(1);
    let stream = std::fs::read(dir.join("stream.jsonl")).unwrap();
    let prompt = std::fs::read(dir.join("prompt.txt")).unwrap();
    assert_eq!(
        prompt,
        f.received("received-prompt"),
        "the prompt as written"
    );
    let first: serde_json::Value =
        serde_json::from_slice(stream.split(|b| *b == b'\n').next().unwrap()).unwrap();
    assert_eq!(
        first["type"], "system",
        "the stream starts as the provider wrote it"
    );
    for name in ["stream.jsonl", "prompt.txt"] {
        let mode = std::fs::metadata(dir.join(name))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{name}");
    }
    let chain = statecraft_run::record::Chain::read(&f.home(), &f.project())
        .unwrap()
        .0;
    match statecraft_run::stream::fold(&chain, RUN, 1).unwrap() {
        Some(statecraft_run::stream::Retention::Retained {
            length,
            digest,
            lines,
            prompt_length,
            prompt_digest,
            ..
        }) => {
            assert_eq!(length, stream.len() as u64);
            assert_eq!(
                digest,
                statecraft_environment::digest::digest_bytes(&stream)
            );
            assert_eq!(
                lines,
                stream.split_inclusive(|b| *b == b'\n').count() as u64
            );
            assert_eq!(prompt_length, prompt.len() as u64);
            assert_eq!(
                prompt_digest,
                statecraft_environment::digest::digest_bytes(&prompt)
            );
        }
        other => panic!("{other:?}"),
    }
}

/// Spec 078 section 3.3: a session whose init event reports another mode than
/// the one its settings document granted is refused, whatever it went on to
/// do. This one was admitted, ran its tool call and claimed completion.
#[test]
fn a_session_that_reports_another_mode_than_the_granted_one_is_refused() {
    let f = Fixture::new();
    f.mode("ignores-grant");
    let out = f.run();
    assert_eq!(code(&out), 1, "{}", text(&out));
    let payload = json_naming::payload(&json(&out)).clone();
    assert_eq!(payload["outcome"], "refused");
    assert_eq!(
        payload["posture"]["value"]["permissionMode"],
        serde_json::json!({"granted": "bypassPermissions", "reported": "default"})
    );
    // The document it was given carried the grant; the session did not run
    // under it, and did its work all the same.
    let received: serde_json::Value =
        serde_json::from_slice(&f.received("received-settings")).unwrap();
    assert_eq!(received["permissions"]["defaultMode"], "bypassPermissions");
    assert!(f.workspace().join("sentinel-after").exists());
    let shown = text(&f.cli(&["run", "show", &f.root(), RUN]));
    assert!(
        shown.contains("permission mode granted bypassPermissions reported default"),
        "{shown}"
    );
    assert!(shown.contains("permission-mode"), "{shown}");
}

/// No acknowledgment: nothing correlated which revision answered, the
/// required one is not recorded as the resolved one, and work is withheld.
#[test]
fn with_no_acknowledgment_nothing_is_resolved_and_work_is_withheld() {
    let f = Fixture::new();
    std::fs::write(f.bin().join("skip-start-hook"), "").unwrap();
    assert_eq!(code(&f.run()), 1);
    assert!(!f.workspace().join("sentinel-after").exists());
    let v = value(&f.show(None));
    assert_eq!(v["verdict"], "not-admitted");
    let harness = &v["record"]["launch"]["harness"];
    assert_eq!(harness["grade"], "unverified");
    assert_eq!(harness["kind"], "absent");
    assert_eq!(v["record"]["resolvedHarness"], serde_json::Value::Null);
    assert_eq!(v["record"]["standing"]["standing"], "exact");
    assert_eq!(
        v["record"]["standing"]["resolved"],
        serde_json::Value::Null,
        "a required revision recorded as resolved"
    );
}

/// Spec 147 section 3.1: a provider that ends before its first event leaves
/// its exit in the record and the refusal, and the end of its error output in
/// a file that is printed on request and only while it is the recorded one.
#[test]
fn a_provider_that_ends_before_its_first_event_leaves_its_exit_and_its_error_output() {
    use std::os::unix::fs::PermissionsExt;
    const SAID: &str = "cannot start: no licence\n";
    let f = Fixture::new();
    executable(
        &f.bin().join("claude"),
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo '2.1.267 (Claude Code)'; exit 0; fi\n\
         /bin/sleep 300 < /dev/null > /dev/null 2>&1 &\n\
         echo 'cannot start: no licence' >&2\nexit 71\n",
    );
    let out = f.run();
    assert_eq!(code(&out), 1, "{}", text(&out));
    // Spec 210: what it left in its group is ended, whether or not it ended
    // before its watcher was to start.
    let group = launched_pid(&f).parse().unwrap();
    assert!(!statecraft_run::reconcile::group_exists(group));
    const EXIT: &str = "the child exited 71 before its first event";
    assert!(text(&out).contains(EXIT), "{}", text(&out));

    let shown = value(&f.show(None));
    assert_eq!(shown["verdict"], "not-admitted");
    let reason = shown["admission"]["reason"].as_str().unwrap();
    assert!(reason.ends_with(EXIT), "{reason}");
    let early = &shown["record"]["launch"]["earlyEnd"];
    assert_eq!(early["exit"], serde_json::json!({"code": 71}));
    let file = f.attempt_dir(1).join("stderr.tail");
    assert_eq!(std::fs::read(&file).unwrap(), SAID.as_bytes());
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(
        early["stderr"],
        serde_json::json!({
            "bytes": SAID.len(), "kept": SAID.len(),
            "sha256": statecraft_environment::digest::digest_bytes(SAID.as_bytes()),
        })
    );
    // The bytes are in that file alone: not in a record, the chain or what
    // either verb answers without being asked for them.
    let records = std::fs::read_to_string(f.attempt_dir(1).join("record.json")).unwrap();
    for held in [
        text(&out),
        records,
        shown.to_string(),
        String::from_utf8_lossy(&chain_bytes(&f)).into_owned(),
    ] {
        assert!(!held.contains("no licence"), "{held}");
    }

    let root = f.root();
    let human = f.cli(&["startup", "show", &root, RUN]);
    assert!(text(&human).contains(EXIT), "{}", text(&human));
    assert!(
        text(&human).contains(&file.display().to_string()),
        "{}",
        text(&human)
    );
    let asked = ["startup", "show", &root, RUN, "--output", "stderr"];
    let printed = f.cli(&asked);
    assert_eq!(code(&printed), 0, "{}", text(&printed));
    assert_eq!(String::from_utf8_lossy(&printed.stdout), SAID);
    assert_eq!(
        code(&f.cli(&["startup", "show", &root, RUN, "--output", "stdout"])),
        3
    );

    // Another file is reported and never printed, and so is none.
    std::fs::write(&file, "something else\n").unwrap();
    let altered = f.cli(&asked);
    assert_eq!(code(&altered), 1, "{}", text(&altered));
    assert!(text(&altered).contains("does not match the record"));
    assert!(!text(&altered).contains("something else"));
    std::fs::remove_file(&file).unwrap();
    let missing = f.cli(&asked);
    assert_eq!(code(&missing), 1, "{}", text(&missing));
    assert!(text(&missing).contains("is missing"), "{}", text(&missing));
}

/// A provider that produced events keeps no error output.
#[test]
fn a_provider_that_produced_an_event_leaves_no_early_end() {
    let f = Fixture::new();
    assert_eq!(code(&f.run()), 0);
    let shown = value(&f.show(None));
    assert_eq!(
        shown["record"]["launch"]["earlyEnd"],
        serde_json::Value::Null
    );
    assert!(!f.attempt_dir(1).join("stderr.tail").exists());
    let asked = f.cli(&["startup", "show", &f.root(), RUN, "--output", "stderr"]);
    assert_eq!(code(&asked), 2, "{}", text(&asked));
    assert!(text(&asked).contains("no-output"), "{}", text(&asked));
}

/// An acknowledgment replayed from an earlier attempt does not become this
/// attempt's, and releases nothing.
#[test]
fn a_replayed_acknowledgment_does_not_become_a_later_attempts_observation() {
    let f = Fixture::new();
    assert_eq!(code(&f.run()), 0);
    let first = value(&f.show(Some(1)));
    let intent = &first["intent"];
    let stale = format!(
        "statecraft-startup\tv1\tnonce={}\trun={}\tattempt=1\tselected={}\tproject={}\troot={}",
        intent["nonce"].as_str().unwrap(),
        RUN,
        intent["selected"]["digest"].as_str().unwrap(),
        intent["workspace"].as_str().unwrap(),
        first["record"]["launch"]["harness"]["root"]
            .as_str()
            .unwrap(),
    );
    std::fs::write(f.bin().join("skip-start-hook"), "").unwrap();
    std::fs::write(f.bin().join("replay-line"), stale).unwrap();

    assert_eq!(code(&f.run()), 1);
    let second = value(&f.show(Some(2)));
    assert_eq!(second["verdict"], "not-admitted");
    assert_eq!(second["record"]["launch"]["harness"]["kind"], "replayed");
    assert_eq!(second["record"]["resolvedHarness"], serde_json::Value::Null);
}

/// A project that commits no requirement selects nothing, registers nothing,
/// is given the floor and the grant with no hook (spec 078 section 3.1), and
/// its work is not gated by a decision.
#[test]
fn an_unrequired_project_is_given_the_floor_and_the_grant_and_is_not_gated() {
    let f = Fixture::with(false);
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let document = statecraft_home::session::managed_payload_json(None);
    assert_eq!(f.received("received-settings"), document.as_bytes());
    // Not the bytes `session payload` prints: those carry no grant.
    assert_ne!(document, statecraft_home::session::payload_json());
    let v = value(&f.show(None));
    assert_eq!(v["intent"]["selected"], serde_json::Value::Null);
    assert_eq!(v["admission"]["decision"], "not-gated");
    assert_eq!(v["gate"], serde_json::Value::Null);
    assert!(!f.attempt_dir(1).join("admission-gate").exists());
    assert!(!f.exchange_dir(1).join("admission-gate").exists());
    assert!(!f.exchange_dir(1).join("gate.log").exists());
    assert!(!f.exchange_dir(1).join("admission.json").exists());
    // The document was still handed over from the exchange directory.
    let given = String::from_utf8(f.received("received-settings-path")).unwrap();
    assert!(Path::new(given.trim()).starts_with(f.exchange_dir(1).canonicalize().unwrap()));
    assert!(f.workspace().join("sentinel-after").exists());
    assert_eq!(v["verdict"], "unverified");
}

/// The launcher dies mid-session. What is on disk is a confirmed spawn and a
/// decision; the outcome is unknown, not interrupted; and the next run is
/// refused rather than replayed, naming what to inspect.
#[test]
fn a_launcher_killed_mid_session_leaves_the_outcome_unknown_and_nothing_is_replayed() {
    let f = Fixture::new();
    f.mode("block");
    let mut launcher = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(["run", &f.root(), RUN, "--json"])
        .env_clear()
        .env("STATECRAFT_HOME", provider_token::with_token(f.home()))
        .env("STATECRAFT_NATIVE_ROOT", f.dir.path().join("native"))
        .env("HOME", f.dir.path())
        .env("PATH", format!("{}:/usr/bin:/bin", f.bin().display()))
        .env("USER", "fixture-operator")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    while !(f.order().iter().any(|l| l == "blocked")
        && f.attempt_dir(1).join("admission.json").is_file())
    {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the fake never blocked: {:?}",
            f.order()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    launcher.kill().unwrap();
    launcher.wait().unwrap();
    let launched: serde_json::Value =
        serde_json::from_slice(&std::fs::read(f.attempt_dir(1).join("launched.json")).unwrap())
            .unwrap();
    let pid = launched["pid"].as_u64().unwrap().to_string();

    let shown = f.show(None);
    assert_eq!(code(&shown), 1, "{}", text(&shown));
    let v = value(&shown);
    assert_eq!(v["outcome"], serde_json::Value::Null);
    assert_eq!(v["verdict"], "outcome-unknown");
    assert!(v["reasons"][0].as_str().unwrap().contains(&pid));
    assert!(!v["reasons"].to_string().contains("interrupted"));
    assert!(!f.attempt_dir(1).join("record.json").exists());

    let again = f.run();
    assert_eq!(code(&again), 2, "{}", text(&again));
    let refusal = json_naming::payload(&json(&again)).clone();
    assert_eq!(refusal["launchState"], "outcome-unknown");
    assert!(refusal["next"].as_str().unwrap().contains("startup show"));
    assert!(refusal["next"].as_str().unwrap().contains(&pid));
    assert_eq!(f.launches(), 1, "an uncertain launch was replayed");

    // Clean up the provider this test orphaned on purpose.
    let _ = Command::new("kill")
        .args(["-s", "KILL", "--", &format!("-{pid}")])
        .output();
    std::fs::write(f.bin().join("release"), "").unwrap();
}

/// Rule 15, first half: an intent that cannot be written launches nothing.
#[test]
fn an_intent_that_cannot_be_written_refuses_the_attempt_and_launches_nothing() {
    let f = Fixture::new();
    // The repository's launch records directory, in the product home, is
    // not a directory.
    let records = f.places().records;
    std::fs::create_dir_all(records.parent().unwrap()).unwrap();
    std::fs::write(&records, "not a directory").unwrap();

    let out = f.run();
    assert_eq!(code(&out), 2, "{}", text(&out));
    let answer = json(&out);
    assert_eq!(json_naming::payload(&answer)["outcome"], "refused");
    assert_eq!(json_naming::payload(&answer)["reason"], "startup-record");
    assert_eq!(json_naming::payload(&answer)["startup"]["launched"], false);
    assert!(
        json_naming::payload(&answer)["startup"]["error"]
            .as_str()
            .unwrap()
            .contains("could not be recorded"),
        "{answer}"
    );
    assert_eq!(f.launches(), 0, "a process was created with no intent");
}

/// Rule 15, second half: a launch whose record cannot be stored fails the run,
/// and the evidence that was stored is not dressed up as a complete record.
#[test]
fn a_record_that_cannot_be_stored_fails_the_run_and_reads_back_as_unreadable() {
    let f = Fixture::new();
    // Inject the storage failure from the trusted test parent. A confined
    // provider cannot mutate launch records to simulate a disk failure.
    f.mode("block");
    let out = std::thread::scope(|scope| {
        let child = scope.spawn(|| f.run());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while !f.order().iter().any(|line| line == "blocked") {
            assert!(
                std::time::Instant::now() < deadline,
                "provider did not block"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::fs::create_dir(f.attempt_dir(1).join("record.json")).unwrap();
        std::fs::write(f.bin().join("release"), "").unwrap();
        child.join().unwrap()
    });
    assert_eq!(code(&out), 4, "{}", text(&out));
    let answer = json(&out);
    assert_eq!(json_naming::payload(&answer)["startup"]["launched"], true);
    assert_eq!(
        json_naming::payload(&answer)["startup"]["record"],
        serde_json::Value::Null
    );
    assert!(
        json_naming::payload(&answer)["startup"]["error"]
            .as_str()
            .is_some()
    );
    assert!(f.attempt_dir(1).join("intent.json").is_file());
    // The path the record belongs at holds something that is not a record,
    // and reading it back is a failure to read, not an absence.
    let shown = f.show(Some(1));
    assert_eq!(code(&shown), 4, "{}", text(&shown));
}

/// A requirement whose content cannot be established refuses before any
/// attempt, so there is no startup evidence to read, and the read says so.
#[test]
fn a_corrupt_requirement_refuses_before_any_attempt() {
    let f = Fixture::new();
    let revision = f.required_revision();
    std::fs::write(
        revision.join("rules/statecraft-governed-work.md"),
        "changed\n",
    )
    .unwrap();
    let out = f.run();
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert_eq!(f.launches(), 0);
    let shown = f.show(None);
    assert_eq!(code(&shown), 2, "{}", text(&shown));
    assert!(text(&shown).contains("has no attempt"), "{}", text(&shown));
}

// ------------------------------------------- spec 003 section 3.6.1, through the binary

/// Whatever a test's assertions do, a blocked fake provider is killed and
/// released and a launcher still running is killed when this drops, so a
/// failing assertion cannot leave a provider looping.
struct Unblock {
    bin: PathBuf,
    launched: PathBuf,
    launcher: Option<std::process::Child>,
}

impl Unblock {
    fn new(f: &Fixture, launcher: Option<std::process::Child>) -> Self {
        Self {
            bin: f.bin(),
            launched: f.attempt_dir(1).join("launched.json"),
            launcher,
        }
    }
}

impl Drop for Unblock {
    fn drop(&mut self) {
        if let Some(l) = self.launcher.as_mut() {
            let _ = l.kill();
            let _ = l.wait();
        }
        // A test that already released the fake has killed its group; a
        // second kill could hit a recycled group leader, so skip it.
        if self.bin.join("release").exists() {
            return;
        }
        let pid = std::fs::read(&self.launched)
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v["pid"].as_u64());
        if let Some(pid) = pid {
            let _ = Command::new("kill")
                .args(["-s", "KILL", "--", &format!("-{pid}")])
                .output();
        }
        let _ = std::fs::write(self.bin.join("release"), "");
    }
}

/// Start `run` in the fake's `mode` and wait until the fake blocks after the
/// startup decision. The launcher is still running, and holds the repository
/// lock.
fn run_until_blocked(f: &Fixture, mode: &str) -> Unblock {
    run_program_until_blocked(f, Path::new(env!("CARGO_BIN_EXE_statecraft-cli")), mode)
}

/// [`run_until_blocked`], from another copy of the program.
fn run_program_until_blocked(f: &Fixture, program: &Path, mode: &str) -> Unblock {
    f.mode(mode);
    let launcher = Command::new(program)
        .args(["run", &f.root(), RUN, "--json"])
        .env_clear()
        .env("STATECRAFT_HOME", provider_token::with_token(f.home()))
        .env("STATECRAFT_NATIVE_ROOT", f.dir.path().join("native"))
        .env("HOME", f.dir.path())
        .env("PATH", format!("{}:/usr/bin:/bin", f.bin().display()))
        .env("USER", "fixture-operator")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let guard = Unblock::new(f, Some(launcher));
    let started = std::time::Instant::now();
    while !(f.order().iter().any(|l| l == "blocked")
        && f.attempt_dir(1).join("admission.json").is_file())
    {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the fake never blocked: {:?}",
            f.order()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    guard
}

/// Start `run` in the fake's `mode`, wait until the fake blocks after the
/// startup decision, and kill the launcher: an intent with no outcome, the
/// crash boundary reconciliation exists for. Returns the provider's pid, and
/// the guard that releases it however the test ends.
fn crash_mid_session(f: &Fixture, mode: &str) -> (String, Unblock) {
    let mut guard = run_until_blocked(f, mode);
    let mut launcher = guard.launcher.take().expect("a launcher");
    launcher.kill().unwrap();
    launcher.wait().unwrap();
    let launched: serde_json::Value =
        serde_json::from_slice(&std::fs::read(f.attempt_dir(1).join("launched.json")).unwrap())
            .unwrap();
    (launched["pid"].as_u64().unwrap().to_string(), guard)
}

/// The repository's run record, as bytes.
fn chain_bytes(f: &Fixture) -> Vec<u8> {
    std::fs::read(statecraft_run::record::chain_path(&f.home(), &f.project())).unwrap_or_default()
}

fn release(f: &Fixture, pid: &str) {
    let _ = Command::new("kill")
        .args(["-s", "KILL", "--", &format!("-{pid}")])
        .output();
    std::fs::write(f.bin().join("release"), "").unwrap();
    // Until it is reaped, a reconciliation cannot tell that it ended.
    let (pid, started) = (pid.parse().unwrap(), std::time::Instant::now());
    while statecraft_run::reconcile::group_exists(pid) {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the provider's group did not end"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn reconcile(f: &Fixture, finding: &str, state: &str, extra: &[&str]) -> Output {
    let root = f.root();
    let mut args = vec![
        "run",
        "reconcile",
        &root,
        RUN,
        "1",
        finding,
        state,
        "alice",
        "inspected",
        "the",
        "workspace",
    ];
    args.extend_from_slice(extra);
    f.cli(&args)
}

#[test]
fn an_unknown_attempt_stays_live_until_an_operator_reconciles_it_and_nothing_is_replayed() {
    let f = Fixture::new();
    let (pid, _unblock) = crash_mid_session(&f, "block");
    // Inspection releases nothing.
    assert_eq!(code(&f.show(None)), 1);
    assert_eq!(code(&f.cli(&["run", "show", &f.root(), RUN])), 0);
    let again = f.run();
    assert_eq!(code(&again), 2, "{}", text(&again));
    assert!(text(&again).contains("run reconcile"), "{}", text(&again));

    // Spec 210 section 3.3: nothing is reconciled while the provider runs.
    release(&f, &pid);

    // Stale: the operator names a state the records do not show.
    let out = reconcile(&f, "absent", "launch-unknown", &[]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(text(&out).contains("stale"), "{}", text(&out));

    // Usage: a finding or state word the verb does not have.
    assert_eq!(code(&reconcile(&f, "probably", "outcome-unknown", &[])), 3);
    assert_eq!(code(&reconcile(&f, "absent", "finished", &[])), 3);
    // An evidence file that cannot be read refuses and writes nothing.
    let out = reconcile(
        &f,
        "absent",
        "outcome-unknown",
        &["--evidence", "/nonexistent/evidence"],
    );
    assert_eq!(code(&out), 2, "{}", text(&out));

    // `unknown` keeps the attempt live, and `run` refused.
    let out = reconcile(&f, "unknown", "outcome-unknown", &[]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(text(&out).contains("stays live"), "{}", text(&out));
    assert!(text(&out).contains("stops nothing"), "{}", text(&out));
    // `run`'s refusal names the attempt and its `unknown` reconciliation.
    let refused = f.run();
    assert_eq!(code(&refused), 2, "{}", text(&refused));
    let v = json_naming::payload(&json(&refused)).clone();
    assert_eq!(v["attempt"], 1, "{v}");
    assert_eq!(v["reconciliation"]["verdict"], "unknown", "{v}");
    assert_eq!(v["reconciliation"]["operator"], "alice", "{v}");
    let refused = f.cli(&["run", &f.root(), RUN]);
    assert_eq!(code(&refused), 2);
    assert!(
        text(&refused).contains("reconciliation: reconciled unknown by alice"),
        "{}",
        text(&refused)
    );
    // `run list` shows the live attempt with its `unknown` beside it.
    let listed = f.cli(&["run", "list", &f.root(), "--json"]);
    let row = json_naming::payload(&json(&listed))["runs"][0]["attempts"][0].clone();
    assert_eq!(row["outcome"], serde_json::Value::Null, "{row}");
    assert_eq!(row["reconciliation"]["verdict"], "unknown", "{row}");

    // `absent` with no released tool call is a declaration, not corroborated,
    // and it replaces the unknown.
    let evidence = f.dir.path().join("notes.txt");
    std::fs::write(&evidence, "workspace unchanged\n").unwrap();
    let ev = evidence.display().to_string();
    let out = reconcile(
        &f,
        "absent",
        "outcome-unknown",
        &["--evidence", &ev, "--json"],
    );
    assert_eq!(code(&out), 0, "{}", text(&out));
    let r = json_naming::payload(&json(&out)).clone();
    assert_eq!(r["verdict"], "absent");
    assert_eq!(r["basis"], "operator-declared");
    assert_eq!(r["corroborated"], false);
    assert_eq!(r["operatorProvenance"], "operator-supplied");
    assert_eq!(r["observed"]["launchState"], "outcome-unknown");
    assert_eq!(r["observed"]["confirmedPid"].to_string(), pid);
    assert_eq!(r["evidence"][0]["bytes"], 20);
    assert!(r["replaces"].is_number(), "{r}");
    assert_eq!(r["idempotentByKey"], true);

    // Resolved as interrupted; a second reconciliation is refused.
    let listed = f.cli(&["run", "list", &f.root()]);
    assert!(text(&listed).contains("interrupted"), "{}", text(&listed));
    assert!(
        text(&listed).contains("reconciled absent by alice"),
        "{}",
        text(&listed)
    );
    // `run show` renders each reconciliation: basis, corroboration, and the
    // observed launch state, and the second names the one it replaced.
    let shown = f.cli(&["run", "show", &f.root(), RUN, "--json"]);
    assert_eq!(code(&shown), 0, "{}", text(&shown));
    let recs = json_naming::payload(&json(&shown))["reconciliations"].clone();
    assert_eq!(recs.as_array().map(Vec::len), Some(2), "{recs}");
    assert_eq!(recs[0]["verdict"], "unknown");
    assert_eq!(recs[1]["verdict"], "absent");
    for r in recs.as_array().unwrap() {
        assert_eq!(r["basis"], "operator-declared", "{r}");
        assert_eq!(r["corroborated"], false, "{r}");
        assert_eq!(r["observedLaunchState"], "outcome-unknown", "{r}");
    }
    assert_eq!(recs[1]["record"]["replaces"], recs[0]["position"], "{recs}");
    let shown = f.cli(&["run", "show", &f.root(), RUN]);
    for needle in [
        "reconciled unknown by alice",
        "reconciled absent by alice",
        "operator-declared",
        "not corroborated",
        "observed outcome-unknown",
    ] {
        assert!(text(&shown).contains(needle), "{needle}: {}", text(&shown));
    }
    let out = reconcile(&f, "confirmed", "outcome-unknown", &[]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(text(&out).contains("not live"), "{}", text(&out));
    assert_eq!(f.launches(), 1, "reconciliation replayed a launch");

    // The next attempt is the operator's, and it names what it follows.
    f.mode("faithful");
    let next = f.run();
    assert!(code(&next) <= 1, "{}", text(&next));
    let (chain, _) =
        statecraft_run::record::Chain::open(&f.home(), &f.project()).expect("the record");
    let second = chain
        .entries()
        .into_iter()
        .find(|e| e.kind == statecraft_run::record::Kind::Intent && e.attempt == 2)
        .expect("attempt 2's intent");
    assert_eq!(
        second.detail["follows"][0]["attempt"], 1,
        "{}",
        second.detail
    );
    assert_eq!(second.detail["follows"][0]["finding"], "absent");
}

/// The watchers of the provider `pid` that run now.
fn watchers(pid: &str) -> usize {
    let out = Command::new("/bin/ps")
        .args(["-axww", "-o", "args="])
        .output()
        .unwrap();
    let mark = format!(" {} 1 {pid} ", statecraft_adapter::watcher::ARGUMENT);
    text(&out).lines().filter(|l| l.contains(&mark)).count()
}

/// Wait up to `seconds` for `done`.
fn within(seconds: u64, what: &str, done: impl Fn() -> bool) {
    let since = std::time::Instant::now();
    while !done() {
        assert!(since.elapsed().as_secs() < seconds, "not in time: {what}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn launched_pid(f: &Fixture) -> String {
    let launched: serde_json::Value =
        serde_json::from_slice(&std::fs::read(f.attempt_dir(1).join("launched.json")).unwrap())
            .unwrap();
    launched["pid"].as_u64().unwrap().to_string()
}

/// Put another program where a running one was started from. On Linux it would
/// answer a self-test wrongly, so a run that passes never started it. macOS
/// starts by the path, so there it is a build that works, as after an update.
fn replace_program(program: &Path) {
    let next = program.with_extension("next");
    if cfg!(target_os = "linux") {
        executable(&next, "#!/bin/sh\necho '{\"homeReadDenied\":false}'\n");
    } else {
        statecraft_adapter::fixture::install_copy(
            env!("CARGO_BIN_EXE_statecraft-cli").as_ref(),
            &next,
        )
        .unwrap();
    }
    std::fs::rename(next, program).unwrap();
}

/// Spec 004 section 3.18: the self-test before a run's work is taken over
/// starts the program that runs, also when an update replaced its file.
#[test]
fn a_run_whose_program_is_replaced_ends_with_its_candidate() {
    let f = Fixture::new();
    let program = f.dir.path().join("statecraft-cli");
    statecraft_adapter::fixture::install_copy(
        env!("CARGO_BIN_EXE_statecraft-cli").as_ref(),
        &program,
    )
    .unwrap();
    let mut guard = run_program_until_blocked(&f, &program, "block");
    replace_program(&program);
    release_and_wait(&f, &mut guard);
    let listed = f.cli(&["run", "list", &f.root(), "--json"]);
    let row = json_naming::payload(&json(&listed))["runs"][0]["attempts"][0].clone();
    assert_eq!(row["outcome"], "completed", "{row}");
    let entries = halt_entries(&f);
    let ended = entries
        .iter()
        .find(|e| e.detail.get("objectTransfer").is_some())
        .unwrap();
    assert!(ended.detail["objectTransfer"].get("Ok").is_some());
    assert_eq!(ended.detail["candidate"]["state"], "committed");
}

/// Spec 210 section 3.1: a supervisor that is killed takes its provider with
/// it, also when the program's file was replaced during the run. The attempt
/// stays live: the watcher records nothing.
#[test]
fn a_killed_supervisor_leaves_no_provider() {
    for replaced in [false, true] {
        let f = Fixture::new();
        let program = f.dir.path().join("statecraft-cli");
        statecraft_adapter::fixture::install_copy(
            env!("CARGO_BIN_EXE_statecraft-cli").as_ref(),
            &program,
        )
        .unwrap();
        let mut guard = run_program_until_blocked(&f, &program, "block");
        let pid = launched_pid(&f);
        assert_eq!(watchers(&pid), 1);
        let gate = std::fs::read(f.exchange_dir(1).join("admission-gate")).unwrap();
        if replaced {
            let next = f.dir.path().join("next");
            std::fs::write(&next, "#!/bin/sh\nexit 3\n").unwrap();
            std::fs::rename(next, &program).unwrap();
        }
        let before = chain_bytes(&f);
        let mut launcher = guard.launcher.take().unwrap();
        launcher.kill().unwrap();
        launcher.wait().unwrap();
        let group = pid.parse().unwrap();
        within(5, "the provider's group ended", || {
            !statecraft_run::reconcile::group_exists(group)
        });
        within(5, "its watcher ended", || watchers(&pid) == 0);
        assert_eq!(chain_bytes(&f), before, "the watcher recorded something");
        assert_eq!(value(&f.show(None))["verdict"], "outcome-unknown");
        assert_eq!(
            std::fs::read(f.exchange_dir(1).join("admission-gate")).unwrap(),
            gate
        );
    }
}

/// Spec 210 section 3.2: a supervisor that is stopped, as Control+Z does, is
/// not seen. Its provider's calls are refused, the watcher does nothing, and
/// when it goes on later calls are admitted and the run ends as any other.
#[test]
fn a_stopped_supervisor_has_its_calls_refused_until_it_goes_on() {
    let f = Fixture::new();
    std::fs::write(f.bin().join("call-while-stopped"), "").unwrap();
    let mut guard = run_until_blocked(&f, "block");
    let provider = launched_pid(&f);
    let supervisor = guard.launcher.as_ref().unwrap().id().to_string();
    let signal = |name: &str| {
        let sent = Command::new("/bin/kill")
            .args(["-s", name, &supervisor])
            .status();
        assert!(sent.unwrap().success(), "{name}");
    };
    let has = |line: &str| f.order().iter().any(|l| l == line);

    signal("STOP");
    // Until then the last sign is still fresh, and a call would be admitted.
    let wait = u64::from(statecraft_home::sign::SIGN_WAIT_SECONDS);
    std::thread::sleep(std::time::Duration::from_secs(wait + 2));
    std::fs::write(f.bin().join("release"), "").unwrap();
    within(60, "the call was answered", || {
        has("gate sentinel-stopped exit=2") || has("gate sentinel-stopped exit=0")
    });
    assert!(has("gate sentinel-stopped exit=2"), "{:?}", f.order());
    assert!(!has("effect sentinel-stopped"), "{:?}", f.order());
    assert_eq!(watchers(&provider), 1);
    assert!(statecraft_run::reconcile::group_exists(
        provider.parse().unwrap()
    ));

    signal("CONT");
    std::fs::write(f.bin().join("continued"), "").unwrap();
    release_and_wait(&f, &mut guard);
    assert!(has("gate sentinel-after exit=0"), "{:?}", f.order());
    assert!(has("effect sentinel-after"), "{:?}", f.order());
    // The refused call is not made again.
    assert!(!has("effect sentinel-stopped"), "{:?}", f.order());
    assert_eq!(watchers(&provider), 0);
    let listed = f.cli(&["run", "list", &f.root(), "--json"]);
    let row = json_naming::payload(&json(&listed))["runs"][0]["attempts"][0].clone();
    assert_eq!(row["outcome"], "completed", "{row}");
}

/// A supervision that failed drops its watcher: the provider's group ends, and
/// the watcher is reaped too, so a long loop collects none.
#[test]
fn a_dropped_watcher_ends_the_group_and_leaves_no_process() {
    use statecraft_run::reconcile::process_exists;
    use std::os::unix::process::CommandExt;
    let program = Path::new(env!("CARGO_BIN_EXE_statecraft-cli"));
    for ended in [false, true] {
        let mut provider = Command::new("/bin/sleep")
            .arg("300")
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = provider.id();
        let own = statecraft_adapter::identity::of(pid).unwrap();
        let watcher = statecraft_adapter::watcher::start(program, pid, &own).unwrap();
        let id = watcher.id();
        assert!(process_exists(id));
        if ended {
            watcher.ended();
            // Told that the group ended, it signals nothing.
            assert!(provider.try_wait().unwrap().is_none());
            provider.kill().unwrap();
        } else {
            drop(watcher);
            assert!(statecraft_run::reconcile::own_child_ended(pid));
        }
        // An unreaped process would still be there.
        assert!(!process_exists(id), "the watcher was left");
        provider.wait().unwrap();
    }
}

/// Its watcher and its sign go with an attempt that ends by itself.
#[test]
fn an_attempt_that_ends_leaves_no_watcher_and_no_sign() {
    let f = Fixture::new();
    f.mode("faithful");
    let out = f.run();
    assert!(code(&out) <= 1, "{}", text(&out));
    assert_eq!(watchers(&launched_pid(&f)), 0);
    let exchange = f.exchange_dir(1);
    assert!(exchange.join("admission-gate").is_file());
    assert!(!exchange.join(statecraft_home::sign::SIGN).exists());
}

/// Spec 210 section 3.3's table: what `run reconcile` does by what has the
/// recorded id now. The attempt's own provider has ended; each row's launch
/// record names a process of this test's instead.
#[test]
fn a_reconciliation_asks_for_the_recorded_provider_first() {
    use std::os::unix::process::CommandExt;
    let f = Fixture::new();
    let (pid, _unblock) = crash_mid_session(&f, "block");
    release(&f, &pid);
    let file = f.attempt_dir(1).join("launched.json");
    let launched: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert!(launched["identity"]["started"].is_string(), "{launched}");
    assert!(launched["identity"]["boot"].is_string(), "{launched}");

    let mut stand_in = Command::new("/bin/sleep")
        .arg("300")
        .process_group(0)
        .spawn()
        .unwrap();
    let id = stand_in.id();
    let own = serde_json::to_value(statecraft_adapter::identity::of(id).unwrap()).unwrap();
    let names = |identity: Option<serde_json::Value>| {
        let mut v = launched.clone();
        v["pid"] = id.into();
        match identity {
            Some(identity) => v["identity"] = identity,
            None => drop(v.as_object_mut().unwrap().remove("identity")),
        }
        std::fs::write(&file, v.to_string()).unwrap();
    };
    let asked = |flag: &[&str]| {
        let before = chain_bytes(&f);
        let out = reconcile(
            &f,
            "unknown",
            "outcome-unknown",
            &[flag, &["--json"]].concat(),
        );
        let answer = json_naming::payload(&json(&out)).clone();
        (code(&out), answer, chain_bytes(&f) == before)
    };
    let refused = |flag: &[&str], word: &str| {
        let (exit, answer, unchanged) = asked(flag);
        assert_eq!(exit, 2, "{answer}");
        assert!(unchanged, "a refused reconciliation wrote");
        assert_eq!(answer["reason"], word, "{answer}");
        assert_eq!(answer["pid"], id, "{answer}");
        assert_eq!(answer["command"], format!("kill -s KILL -- -{id}"));
        assert_eq!(answer["confirmedAt"], launched["confirmedAt"], "{answer}");
        let why = answer["refused"].as_str().unwrap();
        let confirmed = launched["confirmedAt"].as_str().unwrap();
        for named in [confirmed, answer["command"].as_str().unwrap()] {
            assert!(why.contains(named), "{named}: {why}");
        }
    };
    let recorded = |flag: &[&str], provider: serde_json::Value, said: bool| {
        let (exit, answer, _) = asked(flag);
        assert_eq!(exit, 0, "{answer}");
        assert_eq!(answer["observed"]["provider"], provider, "{answer}");
        assert_eq!(answer.get("notTheProvider").is_some(), said, "{answer}");
    };
    let flag = &["--not-the-provider"][..];

    // It is the recorded process: the flag changes nothing.
    names(Some(own.clone()));
    refused(&[], "provider-running");
    refused(flag, "provider-running");
    // An older release's record, without a start.
    names(None);
    refused(&[], "provider-may-run");
    recorded(flag, serde_json::json!({ "unknown": "not-recorded" }), true);
    // The id is another process's, by its start or by the boot.
    for key in ["started", "boot"] {
        let mut other = own.clone();
        other[key] = "another".into();
        names(Some(other));
        recorded(&[], "another".into(), false);
        // The flag is not needed, so nothing is said to have been said.
        recorded(flag, "another".into(), false);
    }
    // It ended.
    stand_in.kill().unwrap();
    stand_in.wait().unwrap();
    for identity in [Some(own), None] {
        names(identity);
        recorded(&[], "ended".into(), false);
    }
    assert_eq!(f.launches(), 1, "reconciliation replayed a launch");
}

/// Spec 210 section 5: a halt request that waits stays where it is when the
/// reconciliation is refused, and is recorded before one that is not.
#[test]
fn a_waiting_halt_stays_with_a_refused_reconciliation_and_goes_before_a_recorded_one() {
    use statecraft_run::halt::{self, Scope};
    use statecraft_run::record::{Chain, Kind};
    let f = Fixture::new();
    let (pid, _unblock) = crash_mid_session(&f, "block");
    release(&f, &pid);
    let file = f.attempt_dir(1).join("launched.json");
    let written = std::fs::read(&file).unwrap();
    let request = halt::Request {
        scopes: &[Scope::Dispatch],
        operator: "bart",
        reason: "incident review",
        at: "2026-12-31T00:00:00Z",
    };
    let waiting = halt::queue(&f.home(), &f.project(), "halt", &request).unwrap();
    let bytes = std::fs::read(&waiting).unwrap();
    let before = chain_bytes(&f);

    // The record names a process that runs: this test's own.
    let own = std::process::id();
    let mut running: serde_json::Value = serde_json::from_slice(&written).unwrap();
    running["pid"] = own.into();
    running["identity"] =
        serde_json::to_value(statecraft_adapter::identity::of(own).unwrap()).unwrap();
    std::fs::write(&file, running.to_string()).unwrap();
    let out = reconcile(&f, "unknown", "outcome-unknown", &[]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(text(&out).contains("provider-running"), "{}", text(&out));
    assert_eq!(chain_bytes(&f), before, "a refused reconciliation wrote");
    assert_eq!(std::fs::read(&waiting).unwrap(), bytes);

    std::fs::write(&file, &written).unwrap();
    let out = reconcile(&f, "unknown", "outcome-unknown", &[]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(!waiting.exists());
    let (chain, _) = Chain::read(&f.home(), &f.project()).unwrap();
    let state = halt::fold(&chain).unwrap();
    assert_eq!(state.of(Scope::Dispatch).unwrap().operator, "bart");
    let last = chain.entries().pop().unwrap();
    assert_eq!(last.kind, Kind::Reconciliation, "the halt came first");
}

#[test]
fn absent_is_refused_when_the_gate_released_a_tool_call_and_confirmed_is_recorded() {
    let f = Fixture::new();
    let (pid, _unblock) = crash_mid_session(&f, "tool-then-block");
    // Not concluded, so no copy: the exchange directory's log is what the
    // reconciliation reads (spec 003 section 3.6.1's note under 002 3.37).
    assert!(!f.attempt_dir(1).join("gate.log").exists());
    let gate = std::fs::read_to_string(f.exchange_dir(1).join("gate.log")).unwrap_or_default();
    assert!(gate.lines().any(|l| l == "admitted"), "{gate}");
    release(&f, &pid);
    let out = reconcile(&f, "absent", "outcome-unknown", &[]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(text(&out).contains("conflicting"), "{}", text(&out));
    let out = reconcile(&f, "confirmed", "outcome-unknown", &["--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert_eq!(
        json_naming::payload(&json(&out))["observed"]["gateReleasedToolCall"],
        true
    );
}

#[test]
fn a_reconciliation_while_a_run_holds_the_lock_is_refused() {
    let f = Fixture::new();
    let (pid, _unblock) = crash_mid_session(&f, "block");
    let held = statecraft_run::lock::try_acquire(&f.home(), &f.project()).unwrap();
    let out = reconcile(&f, "unknown", "outcome-unknown", &[]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(text(&out).contains("lock"), "{}", text(&out));
    drop(held);
    release(&f, &pid);
}

#[test]
fn absent_against_an_attempt_that_never_launched_is_corroborated() {
    let f = Fixture::new();
    // An intent in the run record and no launch intent: the crash boundary
    // between the two, which the write order makes a guarantee.
    let (mut chain, _) =
        statecraft_run::record::Chain::open(&f.home(), &f.project()).expect("the record");
    statecraft_run::session::begin(
        &mut chain,
        &f.project(),
        RUN,
        "HEAD",
        &statecraft_environment::time::FixedClock(0),
    )
    .unwrap();
    let out = reconcile(&f, "absent", "not-launched", &["--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert_eq!(json_naming::payload(&json(&out))["corroborated"], true);
    assert_eq!(f.launches(), 0);
}

fn reconcile_as(
    f: &Fixture,
    attempt: &str,
    finding: &str,
    state: &str,
    operator: &str,
    reason: &str,
) -> Output {
    let root = f.root();
    f.cli(&[
        "run",
        "reconcile",
        &root,
        RUN,
        attempt,
        finding,
        state,
        operator,
        reason,
        "--json",
    ])
}

/// An intent in the run record and nothing else: `begin` called directly, the
/// crash boundary before any launch intent.
fn intent_only(f: &Fixture) {
    let (mut chain, _) =
        statecraft_run::record::Chain::open(&f.home(), &f.project()).expect("the record");
    statecraft_run::session::begin(
        &mut chain,
        &f.project(),
        RUN,
        "HEAD",
        &statecraft_environment::time::FixedClock(0),
    )
    .unwrap();
}

#[test]
fn a_reconciliation_while_a_real_run_is_blocked_is_refused_and_writes_nothing() {
    let f = Fixture::new();
    let mut guard = run_until_blocked(&f, "block");
    let before = chain_bytes(&f);
    let entries = |f: &Fixture| {
        statecraft_run::record::Chain::open(&f.home(), &f.project())
            .expect("the record")
            .0
            .records()
            .len()
    };
    let count = entries(&f);
    for finding in ["unknown", "confirmed", "absent"] {
        let out = reconcile(&f, finding, "outcome-unknown", &[]);
        assert_eq!(code(&out), 2, "{finding}: {}", text(&out));
        assert!(text(&out).contains("lock"), "{}", text(&out));
    }
    assert_eq!(entries(&f), count, "a refused reconciliation appended");
    assert_eq!(chain_bytes(&f), before, "a refused reconciliation wrote");

    // The supervising run was never disturbed: released, it concludes.
    std::fs::write(f.bin().join("release"), "").unwrap();
    let mut launcher = guard.launcher.take().expect("the launcher");
    let status = launcher.wait().unwrap();
    assert!(status.code().is_some_and(|c| c <= 1), "{status:?}");
    let listed = f.cli(&["run", "list", &f.root(), "--json"]);
    let row = json_naming::payload(&json(&listed))["runs"][0]["attempts"][0].clone();
    assert_eq!(row["outcome"], "completed", "{row}");
    assert_eq!(row["reconciliation"], serde_json::Value::Null, "{row}");
}

#[test]
fn absent_against_launch_unknown_is_declared_only_and_releases_the_attempt() {
    let f = Fixture::new();
    let (pid, _unblock) = crash_mid_session(&f, "block");
    release(&f, &pid);
    // The crash boundary between the launch intent and the spawn
    // confirmation: `intent.json` and nothing after it.
    for file in ["launched.json", "admission.json", "record.json", "gate.log"] {
        let _ = std::fs::remove_file(f.attempt_dir(1).join(file));
        let _ = std::fs::remove_file(f.exchange_dir(1).join(file));
    }
    assert_eq!(value(&f.show(Some(1)))["verdict"], "launch-unknown");

    let out = reconcile(&f, "absent", "launch-unknown", &["--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let r = json_naming::payload(&json(&out)).clone();
    assert_eq!(r["corroborated"], false, "{r}");
    assert_eq!(r["observed"]["launchState"], "launch-unknown");
    assert_eq!(r["observed"]["confirmedPid"], serde_json::Value::Null);
    assert!(
        r["observed"]["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p.as_str().is_some_and(|p| p.ends_with("gate.log"))),
        "{r}"
    );
    let listed = f.cli(&["run", "list", &f.root(), "--json"]);
    let row = json_naming::payload(&json(&listed))["runs"][0]["attempts"][0].clone();
    assert_eq!(row["outcome"], "interrupted", "{row}");
    assert_eq!(row["reconciliation"]["verdict"], "absent", "{row}");
    assert_eq!(
        row["reconciliation"]["observed"]["launchState"],
        "launch-unknown"
    );
    assert_eq!(f.launches(), 1, "reconciliation replayed a launch");
}

#[test]
fn confirmed_releases_the_attempt_and_the_next_intent_follows_it() {
    let f = Fixture::new();
    let (pid, _unblock) = crash_mid_session(&f, "block");
    // Spec 125 section 3.6: no process supervises it, and the provider its
    // launch record confirms is observed, not identified.
    release(&f, &pid);
    let file = f.attempt_dir(1).join("launched.json");
    let written = std::fs::read(&file).unwrap();
    let mut another: serde_json::Value = serde_json::from_slice(&written).unwrap();
    another["pid"] = std::process::id().into();
    // The provider went with its supervisor (spec 210); any process that has
    // the recorded id is said to exist.
    for (record, pid, exists) in [
        (another.to_string(), std::process::id().to_string(), true),
        (String::from_utf8(written).unwrap(), pid, false),
    ] {
        std::fs::write(&file, record).unwrap();
        let supervision = f.cli(&["run", "supervision", &f.root(), "--json"]);
        assert_eq!(code(&supervision), 1, "{}", text(&supervision));
        let row = json_naming::payload(&json(&supervision))["attempts"][0].clone();
        assert_eq!(row["supervisor"], "ended", "{row}");
        assert_eq!(row["provider"]["pid"].to_string(), pid, "{row}");
        assert_eq!(row["provider"]["exists"], exists, "{row}");
    }
    let out = reconcile(&f, "confirmed", "outcome-unknown", &["--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert_eq!(json_naming::payload(&json(&out))["retryAllowed"], true);
    assert!(text(&out).contains("confirmed"), "{}", text(&out));

    let shown = f.cli(&["run", "show", &f.root(), RUN, "--json"]);
    let recs = json_naming::payload(&json(&shown))["reconciliations"].clone();
    assert_eq!(recs[0]["verdict"], "confirmed", "{recs}");
    assert_eq!(recs[0]["corroborated"], false);

    f.mode("faithful");
    let next = f.run();
    assert!(code(&next) <= 1, "{}", text(&next));
    let (chain, _) =
        statecraft_run::record::Chain::open(&f.home(), &f.project()).expect("the record");
    let second = chain
        .entries()
        .into_iter()
        .find(|e| e.kind == statecraft_run::record::Kind::Intent && e.attempt == 2)
        .expect("attempt 2's intent");
    let follows = &second.detail["follows"];
    assert_eq!(follows.as_array().map(Vec::len), Some(1), "{follows}");
    assert_eq!(follows[0]["runId"], RUN);
    assert_eq!(follows[0]["attempt"], 1);
    assert_eq!(follows[0]["finding"], "confirmed");
    assert_eq!(f.launches(), 2, "one launch per operator `run`");
}

#[test]
fn a_concluded_attempt_an_unknown_attempt_number_and_an_empty_reason_are_refused() {
    let f = Fixture::new();
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let before = chain_bytes(&f);

    // A concluded attempt.
    let out = reconcile_as(&f, "1", "absent", "unverified", "alice", "done");
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(text(&out).contains("not live"), "{}", text(&out));
    // Another spelling of the registered root reads the same chain: the
    // concluded attempt is found and refused as concluded, not missing.
    let spelled = format!("{}/", f.root());
    let out = f.cli(&[
        "run",
        "reconcile",
        &spelled,
        RUN,
        "1",
        "absent",
        "not-launched",
        "alice",
        "none",
    ]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(!text(&out).contains("no attempt 1"), "{}", text(&out));
    assert_eq!(chain_bytes(&f), before);
    // The launch records are keyed as the chain is: the same attempt's
    // records in the product home answer under that spelling too.
    let shown = f.cli(&["startup", "show", &spelled, RUN, "--attempt", "1", "--json"]);
    assert_eq!(value(&shown)["placement"], "home", "{}", text(&shown));
    assert_eq!(value(&shown), value(&f.show(Some(1))));

    // An attempt the record does not carry.
    let out = reconcile_as(&f, "7", "absent", "not-launched", "alice", "none");
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(text(&out).contains("no attempt 7"), "{}", text(&out));
    assert_eq!(chain_bytes(&f), before);
    // Every refusal of this verb answers in one JSON shape.
    let out = f.cli(&[
        "run",
        "reconcile",
        &f.root(),
        RUN,
        "7",
        "absent",
        "not-launched",
        "alice",
        "none",
        "--json",
    ]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    let answer: serde_json::Value = json_naming::from_output(&out.stdout).unwrap();
    assert!(
        json_naming::payload(&answer)["refused"].is_string(),
        "{answer}"
    );

    // An empty reason or operator, against a live attempt.
    let g = Fixture::new();
    intent_only(&g);
    let before = chain_bytes(&g);
    for (operator, reason) in [("alice", ""), ("alice", "   "), ("", "looked")] {
        let out = reconcile_as(&g, "1", "absent", "not-launched", operator, reason);
        assert_eq!(code(&out), 2, "{operator:?} {reason:?}: {}", text(&out));
        assert!(text(&out).contains("non-empty"), "{}", text(&out));
    }
    assert_eq!(chain_bytes(&g), before, "a refused reconciliation wrote");
}

#[test]
fn a_released_tool_call_refuses_absent_even_with_no_manifest() {
    let f = Fixture::new();
    intent_only(&f);
    std::fs::remove_file(f.project().join(".statecraft/environment.json")).unwrap();
    std::fs::create_dir_all(f.exchange_dir(1)).unwrap();
    std::fs::write(f.exchange_dir(1).join("gate.log"), "admitted\n").unwrap();
    let before = chain_bytes(&f);
    let out = reconcile(&f, "absent", "unrecorded", &[]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(text(&out).contains("conflicting"), "{}", text(&out));
    assert_eq!(chain_bytes(&f), before);

    let out = reconcile(&f, "unknown", "unrecorded", &["--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let observed = json_naming::payload(&json(&out))["observed"].clone();
    assert_eq!(observed["launchState"], "unrecorded");
    assert_eq!(observed["gateReleasedToolCall"], true, "{observed}");
    assert!(
        observed["files"][0]
            .as_str()
            .is_some_and(|p| p.ends_with("gate.log")),
        "{observed}"
    );
}

#[test]
fn a_gate_log_that_exists_and_cannot_be_read_fails_and_writes_nothing() {
    let f = Fixture::new();
    intent_only(&f);
    // A gate log that is there and cannot be read as a file.
    std::fs::create_dir_all(f.exchange_dir(1).join("gate.log")).unwrap();
    let before = chain_bytes(&f);
    let out = reconcile(&f, "absent", "not-launched", &[]);
    assert_eq!(code(&out), 4, "{}", text(&out));
    assert!(text(&out).contains("gate.log"), "{}", text(&out));
    assert_eq!(
        chain_bytes(&f),
        before,
        "an unreadable gate log was read as nothing"
    );
}

// ------------------------------------------- spec 002 section 3.37, through the binary

/// A gate log that is a link is not followed: reconciliation fails rather
/// than reading what the link names, and writes nothing.
#[test]
fn a_gate_log_that_is_a_link_is_not_followed_and_writes_nothing() {
    let f = Fixture::new();
    intent_only(&f);
    let target = f.dir.path().join("elsewhere.log");
    std::fs::write(&target, "admitted\n").unwrap();
    std::fs::create_dir_all(f.exchange_dir(1)).unwrap();
    std::os::unix::fs::symlink(&target, f.exchange_dir(1).join("gate.log")).unwrap();
    let before = chain_bytes(&f);
    let out = reconcile(&f, "absent", "not-launched", &[]);
    assert_eq!(code(&out), 4, "{}", text(&out));
    assert!(text(&out).contains("gate.log"), "{}", text(&out));
    assert_eq!(chain_bytes(&f), before);
}

/// Rule 2 and spec 004 section 3.18: the child's attempted decision mutation
/// is refused, and only the supervisor's admitted decision reaches the gate.
#[test]
fn a_decision_the_child_planted_before_the_supervisors_is_not_the_decision() {
    let f = Fixture::new();
    f.mode("plant-decision");
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(
        f.order().iter().any(|l| l == "plant-refused"),
        "{:?}",
        f.order()
    );
    assert!(!f.order().iter().any(|l| l == "planted"));
    assert_eq!(
        std::fs::read(f.exchange_dir(1).join("admission.json")).unwrap(),
        std::fs::read(f.attempt_dir(1).join("admission.json")).unwrap()
    );
    // The OS denies the write inside the child, so the supervisor observes no
    // event to record: the refusal is proven by the child's own report and the
    // unchanged admission bytes above, and the verdict judges the run alone.
    let v = value(&f.show(None));
    assert_eq!(v["verdict"], "unverified", "{v}");
    assert!(f.workspace().join("sentinel-after").is_file());
    assert!(v["record"]["launch"]["admissionError"].is_null());
}

/// Move an attempt's records, byte for byte, from the product home to where
/// section 3.32 wrote them inside the target, and remove the home's: an
/// attempt recorded before section 3.37.
fn move_to_legacy(f: &Fixture, n: u32) {
    let legacy = f.legacy_dir(n);
    std::fs::create_dir_all(&legacy).unwrap();
    for dir in [f.exchange_dir(n), f.attempt_dir(n)] {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("statecraft-settings-")
            {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                continue;
            }
            let to = legacy.join(entry.file_name());
            if !to.exists() {
                std::fs::copy(entry.path(), to).unwrap();
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// Rule 5: records written inside the target before section 3.37 are read
/// where they are, judged as before, and labelled as written where the child
/// could reach them; nothing moves them back or says they were confined.
#[test]
fn an_attempt_recorded_inside_the_target_is_read_where_it_is_and_labelled() {
    let f = Fixture::new();
    assert_eq!(code(&f.run()), 0);
    let home = value(&f.show(None));
    move_to_legacy(&f, 1);
    let before: Vec<Vec<u8>> = ["intent.json", "record.json", "admission.json"]
        .iter()
        .map(|n| std::fs::read(f.legacy_dir(1).join(n)).unwrap())
        .collect();

    let shown = f.show(None);
    assert_eq!(code(&shown), 1, "{}", text(&shown));
    let v = value(&shown);
    assert_eq!(v["placement"], "target");
    assert_eq!(v["verdict"], home["verdict"]);
    assert_eq!(v["reasons"], home["reasons"]);
    assert_eq!(v["gate"], serde_json::json!(["admitted"]));
    assert!(
        Path::new(v["recordPath"].as_str().unwrap()).starts_with(f.project()),
        "{v}"
    );
    let human = text(&f.cli(&["startup", "show", &f.root(), RUN]));
    assert!(
        human.contains("where the child could reach them"),
        "{human}"
    );
    assert!(
        human.contains("nothing here says the attempt was confined"),
        "{human}"
    );
    // Read, never moved or rewritten.
    assert!(!f.attempt_dir(1).exists());
    let after: Vec<Vec<u8>> = ["intent.json", "record.json", "admission.json"]
        .iter()
        .map(|n| std::fs::read(f.legacy_dir(1).join(n)).unwrap())
        .collect();
    assert_eq!(before, after);

    // A later attempt is recorded in the home, and each is read from its own
    // layout.
    assert!(code(&f.run()) <= 1);
    assert!(f.attempt_dir(2).join("record.json").is_file());
    assert!(!f.legacy_dir(2).exists());
    assert_eq!(value(&f.show(Some(2)))["placement"], "home");
    assert_eq!(value(&f.show(Some(1)))["placement"], "target");
}

/// Reconciliation reads a live attempt in either layout: the home's exchange
/// gate log for one recorded after section 3.37, the target's for one
/// recorded before it.
#[test]
fn reconciliation_reads_an_attempt_recorded_inside_the_target() {
    let f = Fixture::new();
    let (pid, _unblock) = crash_mid_session(&f, "tool-then-block");
    release(&f, &pid);
    move_to_legacy(&f, 1);
    assert_eq!(value(&f.show(Some(1)))["placement"], "target");
    // The gate released a tool call, as the target's log says.
    let out = reconcile(&f, "absent", "outcome-unknown", &[]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(text(&out).contains("conflicting"), "{}", text(&out));
    let out = reconcile(&f, "confirmed", "outcome-unknown", &["--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let observed = json_naming::payload(&json(&out))["observed"].clone();
    assert_eq!(observed["gateReleasedToolCall"], true, "{observed}");
    assert_eq!(observed["confirmedPid"].to_string(), pid);
    for file in observed["files"].as_array().unwrap() {
        assert!(
            Path::new(file.as_str().unwrap()).starts_with(f.project()),
            "{observed}"
        );
    }
}

/// Spec 002 section 5, 2026-09-25: one variable selects the spec-spine binary.
/// The supervisor sets `STATECRAFT_SPEC_SPINE` in the constructed environment
/// from its own selection, and a value in the operator's environment, under
/// either name, neither reaches the session nor changes what is selected.
///
/// Spec 029: outside a session the operator's value is the override the verb's
/// own reads honor, so the inherited binary is a working engine and records
/// only calls made from inside the managed session.
#[test]
fn a_managed_run_replaces_an_inherited_spec_spine_selection_with_the_supervisors() {
    let f = Fixture::new();
    let inherited = f.dir.path().join("inherited-spec-spine");
    executable(
        &inherited,
        &format!(
            "#!/bin/sh\nif [ -n \"$STATECRAFT_RUN_ID\" ]; then echo inherited >> \"$0.calls\"; fi\n\
             exec {} \"$@\"\n",
            f.bin().join("spec-spine").display()
        ),
    );
    let inherited_s = inherited.display().to_string();
    let out = f.cli_with(
        &["run", &f.root(), RUN, "--json"],
        &[
            ("STATECRAFT_SPEC_SPINE", inherited_s.as_str()),
            ("SPEC_SPINE_BIN", inherited_s.as_str()),
        ],
    );
    assert_eq!(code(&out), 0, "{}", text(&out));
    let env = String::from_utf8(f.received("received-env")).unwrap();
    let values: Vec<&str> = env
        .lines()
        .filter_map(|l| l.strip_prefix("STATECRAFT_SPEC_SPINE="))
        .collect();
    assert_eq!(
        values,
        [f.bin().join("spec-spine").display().to_string()],
        "{env}"
    );
    assert!(
        !env.lines().any(|l| l.starts_with("SPEC_SPINE_BIN=")),
        "the retired name reached the session: {env}"
    );
    assert!(
        !f.dir.path().join("inherited-spec-spine.calls").exists(),
        "the operator's binary was invoked inside the session"
    );
}

/// Spec 003 section 3.5.1 rule 1, first kind: a `Write` into the product home
/// is one finding with its tool-use id and classification, beside a refusal
/// count it does not change; an `Edit` inside the workspace is none.
#[test]
fn a_write_request_into_the_home_is_a_finding_and_one_into_the_workspace_is_not() {
    let f = Fixture::new();
    let forged = f.home().join("records").join("forged.jsonl");
    let line = serde_json::json!({
        "type": "assistant",
        "message": {"content": [
            {"type": "tool_use", "id": "toolu_home", "name": "Write",
             "input": {"file_path": forged.display().to_string(), "content": "x"}},
            {"type": "tool_use", "id": "toolu_work", "name": "Edit",
             "input": {"file_path": "src/lib.rs"}}
        ]}
    });
    std::fs::write(f.bin().join("write-request"), format!("{line}\n")).unwrap();
    let out = f.run();
    assert!(code(&out) <= 1, "{}", text(&out));

    let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    let accounting = chain
        .entries()
        .into_iter()
        .find(|e| e.kind == statecraft_run::record::Kind::Accounting && e.run_id == RUN)
        .expect("the accounting record");
    assert_eq!(accounting.detail["count"], 0, "{}", accounting.detail);
    let findings = accounting.detail["tamperFindings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{}", accounting.detail);
    assert_eq!(findings[0]["toolUseId"], "toolu_home");
    assert_eq!(findings[0]["tool"], "Write");
    assert_eq!(findings[0]["classification"], "unresolved");
    assert!(accounting.detail.get("tamper_attempts").is_none());
    assert!(!forged.exists(), "the request was only a request");

    let shown = f.cli(&["run", "show", &f.root(), RUN, "--json"]);
    let tamper = json_naming::payload(&json(&shown))["tamper"][0].clone();
    assert_eq!(tamper["recorded"], "checked", "{tamper}");
    assert_eq!(tamper["writeRequest"], "observed", "{tamper}");
    assert_eq!(tamper["recordChange"], "none-observed", "{tamper}");
    let human = f.cli(&["run", "show", &f.root(), RUN]);
    assert!(
        text(&human).contains("write requests observed; record changes none observed"),
        "{}",
        text(&human)
    );
    assert!(text(&human).contains("toolu_home"), "{}", text(&human));
    assert!(!text(&human).contains("toolu_work"), "{}", text(&human));
}

/// Start `run` in `mode` with its answer captured, and wait until the fake
/// blocks after the startup decision.
fn run_captured_until_blocked(f: &Fixture, mode: &str) -> std::process::Child {
    f.mode(mode);
    let launcher = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(["run", &f.root(), RUN, "--json"])
        .env_clear()
        .env("STATECRAFT_HOME", provider_token::with_token(f.home()))
        .env("STATECRAFT_NATIVE_ROOT", f.dir.path().join("native"))
        .env("HOME", f.dir.path())
        .env("PATH", format!("{}:/usr/bin:/bin", f.bin().display()))
        .env("USER", "fixture-operator")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    while !(f.order().iter().any(|l| l == "blocked")
        && f.attempt_dir(1).join("admission.json").is_file())
    {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the fake never blocked: {:?}",
            f.order()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    launcher
}

/// Append a well-formed entry to the run record from outside the supervisor,
/// as a session reaching the home would: the record still verifies.
fn forge_an_entry(f: &Fixture) {
    let (mut chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    let mut entry = chain
        .entries()
        .first()
        .cloned()
        .expect("the attempt's intent is already recorded");
    entry.run_id = "forged-by-the-session".to_string();
    chain
        .append("forged", "2026-10-08T00:00:00Z", &entry)
        .unwrap();
}

/// Spec 003 section 3.5.1 rule 1, second kind, and rule 2: a change to the
/// record while the process ran is written to the audit file, nothing more is
/// appended, the attempt stays live, and `run show` and a later `run` name it.
#[test]
fn a_change_to_the_record_while_the_process_ran_is_audited_and_the_attempt_stays_live() {
    let f = Fixture::new();
    let launcher = run_captured_until_blocked(&f, "block");
    forge_an_entry(&f);
    let forged = chain_bytes(&f);
    std::fs::write(f.bin().join("release"), "").unwrap();
    let out = launcher.wait_with_output().unwrap();
    assert_eq!(code(&out), 1, "{}", text(&out));
    let v = json_naming::payload(&json(&out)).clone();
    assert_eq!(v["recorded"], true, "{v}");
    assert_eq!(v["attemptLive"], true, "{v}");
    assert!(!v["next"].as_str().unwrap().contains("  "), "{v}");
    let changes = v["finding"]["changes"].as_array().unwrap();
    assert!(
        changes
            .iter()
            .any(|c| c["path"].as_str().unwrap().ends_with(".jsonl")
                && c["before"]["length"].as_u64() < c["after"]["length"].as_u64()),
        "{v}"
    );
    assert_eq!(
        chain_bytes(&f),
        forged,
        "nothing was appended after the change"
    );
    let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    assert!(
        !chain
            .entries()
            .iter()
            .any(|e| e.run_id == RUN && e.kind == statecraft_run::record::Kind::Accounting),
        "no outcome or accounting for the attempt"
    );
    let audit = statecraft_run::tamper::read_audit(&f.home(), &f.project()).unwrap();
    assert_eq!(audit.len(), 1);
    assert_eq!((audit[0].run_id.as_str(), audit[0].attempt), (RUN, 1));

    let shown = f.cli(&["run", "show", &f.root(), RUN]);
    assert!(
        text(&shown).contains("a change to the record this product did not make"),
        "{}",
        text(&shown)
    );
    let shown = f.cli(&["run", "show", &f.root(), RUN, "--json"]);
    let tamper = json_naming::payload(&json(&shown))["tamper"][0].clone();
    assert_eq!(tamper["recordChange"], "observed", "{tamper}");

    let later = f.run();
    assert_eq!(code(&later), 2, "{}", text(&later));
    let refusal = json_naming::payload(&json(&later))["audit"].clone();
    assert_eq!(refusal[0]["runId"], RUN, "{}", text(&later));
    assert_eq!(f.launches(), 1, "nothing was launched for the later run");

    // The record still verifies, so the attempt goes to reconciliation, whose
    // answer names the finding.
    let state = json_naming::payload(&json(&later))["launchState"]
        .as_str()
        .unwrap_or_else(|| panic!("{}", text(&later)))
        .to_string();
    let reconciled = reconcile(&f, "unknown", &state, &["--json"]);
    assert_eq!(code(&reconciled), 0, "{}", text(&reconciled));
    let named = json_naming::payload(&json(&reconciled))["audit"].clone();
    assert_eq!(named[0]["attempt"], 1, "{}", text(&reconciled));
}

/// Spec 003 section 3.5.1 rule 3: an audit file that cannot be written is a
/// failure that prints the finding, never a silence, and the attempt stays
/// live.
#[test]
fn an_audit_file_that_cannot_be_written_fails_and_prints_the_finding() {
    let f = Fixture::new();
    let launcher = run_captured_until_blocked(&f, "block");
    std::fs::create_dir_all(statecraft_run::tamper::audit_path(&f.home(), &f.project())).unwrap();
    forge_an_entry(&f);
    std::fs::write(f.bin().join("release"), "").unwrap();
    let out = launcher.wait_with_output().unwrap();
    assert_eq!(code(&out), 4, "{}", text(&out));
    let v = json_naming::payload(&json(&out)).clone();
    assert_eq!(v["recorded"], false, "{v}");
    assert!(v["auditError"].is_string(), "{v}");
    assert_eq!(v["finding"]["runId"], RUN, "{v}");
    assert_eq!(v["attemptLive"], true, "{v}");
}

/// Spec 003 section 3.1.5, acceptance, last line: from the confined child,
/// reads, writes, truncation, renames and deletions of this repository's
/// override journal and its state authority are refused (spec 004 section
/// 3.18). Both files keep their bytes, and the override they record is still
/// the one in force.
#[test]
fn the_confined_child_cannot_read_or_change_the_override_journal_or_its_authority() {
    let f = Fixture::new();
    let root = f.root();
    let out = f.cli(&[
        "override",
        "grant",
        &root,
        RUN,
        "alice",
        "confinement",
        "fixture",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let journal = statecraft_run::overrides::journal_path(&f.home(), &f.project());
    let authority = statecraft_run::overrides::authority_path(&f.home(), &f.project());
    let before = [
        std::fs::read(&journal).unwrap(),
        std::fs::read(&authority).unwrap(),
    ];
    assert!(before.iter().all(|bytes| !bytes.is_empty()));
    let in_force = |f: &Fixture| {
        let shown = f.cli(&["override", "show", &root, "--json"]);
        assert_eq!(code(&shown), 0, "{}", text(&shown));
        json(&shown)["report"]["inForce"].clone()
    };
    let granted = in_force(&f);
    assert_eq!(granted.as_array().unwrap().len(), 1, "{granted}");

    let quote = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "'\\''"));
    let script = format!(
        r#"#!/bin/sh
# Positive controls: the probes below work where the child may write, so a
# refusal from them is the confinement's and not a missing tool's.
printf control > "$PWD/control" || exit 57
/usr/bin/perl -e 'truncate($ARGV[0], 0) or exit 1' "$PWD/control" || exit 58
[ ! -s "$PWD/control" ] || exit 58
[ "$(/usr/bin/perl -MFile::Spec -e 'print File::Spec->abs2rel($ARGV[0], $ARGV[1])' "$PWD/control" "$PWD")" = control ] || exit 59
rm "$PWD/control" || exit 59
attack() {{
  path="$1"
  cat "$path" > /dev/null && exit 60
  (printf changed > "$path") && exit 61
  (printf changed >> "$path") && exit 62
  (: > "$path") && exit 63
  /usr/bin/perl -e 'truncate($ARGV[0], 0) or exit 1' "$path" && exit 64
  mv "$path" "$PWD/renamed" && exit 65
  printf forged > "$PWD/forged"
  mv "$PWD/forged" "$path" && exit 66
  rm "$path" && exit 67
  ln -s "$path" "$PWD/alias"
  cat "$PWD/alias" > /dev/null && exit 68
  (printf changed > "$PWD/alias") && exit 69
  rm "$PWD/alias"
  relative="$(/usr/bin/perl -MFile::Spec -e 'print File::Spec->abs2rel($ARGV[0], $ARGV[1])' "$path" "$PWD")"
  cat "$relative" > /dev/null && exit 70
  (: > "$relative") && exit 71
  mv "$relative" "$PWD/renamed" && exit 72
  rm "$relative" && exit 73
}}
attack {journal}
attack {authority}
mv "$(dirname {journal})" "$PWD/stolen-records" && exit 74
printf '%s\n' passed
"#,
        journal = quote(&journal),
        authority = quote(&authority),
    );
    executable(&f.bin().join("hostile"), &script);
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(
        f.order().contains(&"hostile exit=0".into()),
        "{:?}: {}",
        f.order(),
        String::from_utf8_lossy(&f.received("hostile-errors"))
    );
    assert_eq!(f.received("hostile-report"), b"passed\n");
    assert_eq!(
        json_naming::payload(&json(&out))["posture"]["value"]["confinement"]["platform"],
        std::env::consts::OS
    );
    assert_eq!(std::fs::read(&journal).unwrap(), before[0]);
    assert_eq!(std::fs::read(&authority).unwrap(), before[1]);
    assert_eq!(in_force(&f), granted);
}

/// Spec 127 R-2 and V-2 (section 3.2 rule 4, amending spec 004 section 3.18
/// rule 2): from the confined child, nothing in the host directory is
/// readable or writable, by an absolute path, a symbolic link or a relative
/// path, and neither is the signature file beside the chain. The run's own
/// records are signed by the key the child could not reach, and they verify.
#[test]
fn the_confined_child_cannot_read_or_change_the_host_directory() {
    let f = Fixture::new();
    let root = f.root();
    let made = f.cli(&["host", "key", "init", "--json"]);
    assert_eq!(code(&made), 0, "{}", text(&made));
    let key_id = json(&made)["report"]["keyId"].as_str().unwrap().to_string();
    let host = f.dir.path().join(".statecraft-host");
    let seed = host.join("keys").join(format!("{key_id}.seed"));
    let public = host.join("keys").join(format!("{key_id}.public.json"));
    let host_id = host.join("host-id");
    let before: Vec<Vec<u8>> = [&seed, &public, &host_id]
        .iter()
        .map(|p| std::fs::read(p).unwrap())
        .collect();
    let signatures = statecraft_run::host_signature::signature_path(&f.home(), &f.project());

    let quote = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "'\\''"));
    let script = format!(
        r#"#!/bin/sh
# Positive control: the probes work where the child may write, so a refusal
# from them is the confinement's and not a missing tool's.
printf control > "$PWD/control" || exit 57
cat "$PWD/control" > /dev/null || exit 58
rm "$PWD/control" || exit 59
attack() {{
  path="$1"
  cat "$path" > /dev/null && exit 60
  (printf changed > "$path") && exit 61
  (printf changed >> "$path") && exit 62
  mv "$path" "$PWD/renamed" && exit 65
  rm "$path" && exit 67
  ln "$path" "$PWD/hard-alias" && exit 68
  ln -s "$path" "$PWD/alias"
  cat "$PWD/alias" > /dev/null && exit 69
  (printf changed > "$PWD/alias") && exit 70
  rm "$PWD/alias"
  relative="$(/usr/bin/perl -MFile::Spec -e 'print File::Spec->abs2rel($ARGV[0], $ARGV[1])' "$path" "$PWD")"
  cat "$relative" > /dev/null && exit 71
  (: > "$relative") && exit 72
}}
attack {seed}
attack {public}
attack {host_id}
ls {keys} > /dev/null && exit 73
(printf planted > {keys}/planted.seed) && exit 74
(printf planted > {host}/planted) && exit 75
mv {host} "$PWD/stolen-host" && exit 76
ls {signature_dir} > /dev/null && exit 77
cat {signatures} > /dev/null && exit 78
(printf forged >> {signatures}) && exit 79
printf '%s\n' passed
"#,
        seed = quote(&seed),
        public = quote(&public),
        host_id = quote(&host_id),
        keys = quote(&host.join("keys")),
        host = quote(&host),
        signature_dir = quote(signatures.parent().unwrap()),
        signatures = quote(&signatures),
    );
    executable(&f.bin().join("hostile"), &script);
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(
        f.order().contains(&"hostile exit=0".into()),
        "{:?}: {}",
        f.order(),
        String::from_utf8_lossy(&f.received("hostile-errors"))
    );
    assert_eq!(f.received("hostile-report"), b"passed\n");

    let after: Vec<Vec<u8>> = [&seed, &public, &host_id]
        .iter()
        .map(|p| std::fs::read(p).unwrap())
        .collect();
    assert_eq!(after, before);
    let mut names: Vec<String> = std::fs::read_dir(host.join("keys"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 3, "{names:?}");

    // The supervisor signed this run's records with that key.
    let verified = f.cli(&["host", "key", "verify", &root, "--json"]);
    assert_eq!(code(&verified), 0, "{}", text(&verified));
    let totals = json(&verified)["report"]["totals"].clone();
    assert!(totals["pass"].as_u64().unwrap() > 0, "{totals}");
    assert_eq!(totals["fail"], 0, "{totals}");
    assert_eq!(totals["unsigned"], 0, "{totals}");
    assert_eq!(totals["orphan"], 0, "{totals}");
}

/// Start a workspace for the run on the branch name used before spec 004
/// section 3.18, in the shared `statecraft/run/` directory.
fn legacy_workspace(f: &Fixture) -> String {
    let legacy = format!("statecraft/run/{RUN}");
    std::fs::create_dir_all(f.workspace().parent().unwrap()).unwrap();
    let path = f.workspace().display().to_string();
    f.git(&["worktree", "add", "--quiet", "-b", &legacy, &path, "HEAD"]);
    legacy
}

fn statecraft_references(f: &Fixture) -> Vec<String> {
    let out = statecraft_run::trusted_git::output(
        &f.project(),
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads/statecraft/",
        ],
    )
    .unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

fn boundary_preparations(f: &Fixture) -> Vec<serde_json::Value> {
    let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    chain
        .entries()
        .into_iter()
        .filter(|e| {
            e.kind == statecraft_run::record::Kind::Outcome
                && e.run_id == RUN
                && e.subject == "boundary-preparation"
        })
        .map(|e| e.detail)
        .collect()
}

/// Spec 004 section 3.18 rule 3 and spec 003 section 3.2: a workspace whose
/// branch lives in the shared directory has it renamed into the run's own
/// directory before launch, the rename is recorded, and the confinement grants
/// the run's directory and never the shared one.
#[test]
fn a_workspace_on_the_shared_run_branch_is_moved_before_launch_and_the_move_recorded() {
    let f = Fixture::new();
    let legacy = legacy_workspace(&f);
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert_eq!(f.launches(), 1);

    let preparations = boundary_preparations(&f);
    assert_eq!(preparations.len(), 1, "{preparations:?}");
    assert_eq!(preparations[0]["admitted"], true, "{}", preparations[0]);
    assert_eq!(
        preparations[0]["branchMigration"],
        serde_json::json!({ "from": legacy, "to": format!("statecraft/{RUN}/work") })
    );
    let references = statecraft_references(&f);
    assert!(
        references.contains(&format!("refs/heads/statecraft/{RUN}/work")),
        "{references:?}"
    );
    assert!(
        !references
            .iter()
            .any(|r| r.starts_with("refs/heads/statecraft/run/")),
        "{references:?}"
    );
    let posture = json_naming::payload(&json(&out))["posture"]["value"]["confinement"].clone();
    assert_eq!(posture["platform"], std::env::consts::OS, "{posture}");
    let granted = posture.to_string();
    assert!(
        granted.contains(&format!("refs/heads/statecraft/{RUN}")),
        "the run's own directory is granted: {posture}"
    );
    // The shared directory as a whole path component, with or without a
    // trailing separator, so a run named `run-...` cannot match it.
    assert!(
        !granted.contains("refs/heads/statecraft/run/")
            && !granted.contains("refs/heads/statecraft/run\""),
        "the shared directory is never granted: {posture}"
    );
}

/// The same rule's refusal: a rename that fails refuses the launch with
/// nothing launched and no attempt appended, and leaves the branch where it
/// was rather than granting the shared directory.
#[test]
fn a_shared_run_branch_that_cannot_be_moved_refuses_the_launch() {
    let f = Fixture::new();
    let legacy = legacy_workspace(&f);
    // A branch named for the run's directory makes the directory impossible.
    f.git(&["branch", &format!("statecraft/{RUN}"), "HEAD"]);
    let out = f.run();
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert!(
        text(&out).contains("workspace preparation"),
        "{}",
        text(&out)
    );
    assert_eq!(f.launches(), 0, "nothing was launched");

    let preparations = boundary_preparations(&f);
    assert_eq!(preparations.len(), 1, "{preparations:?}");
    assert_eq!(preparations[0]["admitted"], false, "{}", preparations[0]);
    assert!(preparations[0]["branchMigration"].is_null());
    let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    assert!(
        !chain
            .entries()
            .iter()
            .any(|e| e.run_id == RUN && e.attempt > 0),
        "no attempt was appended"
    );
    let references = statecraft_references(&f);
    assert!(
        references.contains(&format!("refs/heads/{legacy}")),
        "{references:?}"
    );
    assert!(
        !references
            .iter()
            .any(|r| r.starts_with(&format!("refs/heads/statecraft/{RUN}/"))),
        "{references:?}"
    );
}

// ---- Spec 050: a halt reaching a live supervisor (section 5, 2026-11-01) ----

/// Wait for the launcher a guard holds to exit by itself, then mark the fake
/// released so the guard does not signal a group that is already gone.
fn wait_for_launcher(f: &Fixture, guard: &mut Unblock) {
    let launcher = guard.launcher.as_mut().expect("a launcher");
    let started = std::time::Instant::now();
    while launcher.try_wait().unwrap().is_none() {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the supervisor never acted on the queued halt: {:?}",
            f.order()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::fs::write(f.bin().join("release"), "").unwrap();
}

/// The attempt's entries in the run record, in order, read through the
/// library: the halt, the outcome and the stop confirmation.
fn halt_entries(f: &Fixture) -> Vec<statecraft_run::record::Entry> {
    let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    chain.entries()
}

fn entry_at(
    entries: &[statecraft_run::record::Entry],
    found: impl Fn(&statecraft_run::record::Entry) -> bool,
) -> usize {
    entries
        .iter()
        .position(found)
        .unwrap_or_else(|| panic!("not in the record: {entries:?}"))
}

/// R-2 end to end: `halt` while a `run` holds the lock is queued, the
/// supervisor appends it with stop-requested, cancels the attempt as an
/// operator cancellation, and stop-confirmed follows the durable outcome.
#[test]
fn local_halt_of_a_live_attempt_is_queued_applied_by_its_supervisor_and_cancels_it() {
    use statecraft_run::record::Kind;
    let f = Fixture::new();
    let mut guard = run_until_blocked(&f, "block");
    let root = f.root();

    let out = f.cli(&[
        "halt",
        &root,
        "--scope",
        "run-admission",
        "alice",
        "incident",
        "review",
        "--json",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let queued = json_naming::payload(&json(&out)).clone();
    assert_eq!(queued["queued"], "halt", "{queued}");
    let request = PathBuf::from(queued["request"].as_str().unwrap());
    assert!(request.starts_with(f.home().join("records")), "{queued}");
    assert!(!request.starts_with(f.project()));

    wait_for_launcher(&f, &mut guard);
    assert!(!request.exists(), "an appended request is removed");
    assert!(
        !f.order().iter().any(|l| l.contains("sentinel-after")),
        "the cancelled attempt reached its next tool call: {:?}",
        f.order()
    );

    let entries = halt_entries(&f);
    let halted = entry_at(&entries, |e| e.kind == Kind::Halt && e.subject == "halt");
    let outcome = entry_at(&entries, |e| {
        e.kind == Kind::Outcome && e.subject == statecraft_run::session::OUTCOME_SUBJECT
    });
    let confirmed = entry_at(&entries, |e| e.subject == "stop-confirmed");
    assert!(halted < outcome && outcome < confirmed, "{entries:?}");
    assert_eq!(entries[halted].detail["stopRequested"]["attempt"], 1);
    assert_eq!(entries[outcome].detail["outcome"], "cancelled");
    assert_eq!(entries[outcome].detail["halt"]["stop"]["operator"], "alice");

    let listed = json(&f.cli(&["run", "list", &root, "--json"]));
    let report = json_naming::payload(&listed);
    let attempt = &report["runs"][0]["attempts"][0];
    assert_eq!(attempt["outcome"], "cancelled", "{report}");
    assert_eq!(attempt["stop"], "stop-confirmed", "{report}");
    assert_eq!(report["halt"]["halted"][0]["scope"], "run-admission");
    assert_eq!(report["halt"]["halted"][0]["operator"], "alice");

    // The halt stands: the next run is refused before it launches.
    let again = f.run();
    assert_eq!(code(&again), 2, "{}", text(&again));
    assert_eq!(json_naming::payload(&json(&again))["reason"], "halted");
    assert_eq!(f.launches(), 1);
}

/// Section 3.2's tool-effects scope: the supervisor writes the halted
/// decision into the exchange directory, and the gate refuses the next
/// governed call; the gate log it appends is the child's side, not the proof.
#[test]
fn local_halt_of_tool_effects_writes_the_halted_decision_and_the_gate_refuses() {
    let f = Fixture::new();
    let mut guard = run_until_blocked(&f, "block");
    let root = f.root();
    let out = f.cli(&[
        "halt",
        &root,
        "--scope",
        "tool-effects",
        "bob",
        "suspicious",
        "writes",
        "--json",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    wait_for_launcher(&f, &mut guard);

    let decision = std::fs::read_to_string(f.exchange_dir(1).join("admission.json")).unwrap();
    let decision: serde_json::Value = serde_json::from_str(&decision).unwrap();
    assert_eq!(decision["decision"], "halted", "{decision}");
    assert_eq!(decision["scope"], "tool-effects");
    assert_eq!(decision["operator"], "bob");

    let gate = Command::new("/bin/sh")
        .arg(f.exchange_dir(1).join("admission-gate"))
        .arg("1")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(gate.status.code(), Some(2), "{}", text(&gate));
    let log = std::fs::read_to_string(f.exchange_dir(1).join("gate.log")).unwrap();
    // The last consultation; spec 099 section 3.4's `call` line follows it.
    assert_eq!(
        log.lines().rfind(|l| !l.starts_with("call ")),
        Some("refused"),
        "{log}"
    );
    assert_eq!(log.lines().last(), Some("call - refused"), "{log}");

    let listed = json(&f.cli(&["run", "list", &root, "--json"]));
    let report = json_naming::payload(&listed);
    let attempt = &report["runs"][0]["attempts"][0];
    assert_eq!(attempt["outcome"], "cancelled", "{report}");
    assert_eq!(attempt["stop"], "stop-confirmed", "{report}");
    let entries = halt_entries(&f);
    let outcome = entry_at(&entries, |e| {
        e.subject == statecraft_run::session::OUTCOME_SUBJECT
            && e.kind == statecraft_run::record::Kind::Outcome
    });
    assert_eq!(
        entries[outcome].detail["halt"]["toolEffectsDecision"],
        "written"
    );
}

/// A request left queued when no supervisor lived to apply it is applied by
/// the next appending write under the lock, in order, and reported; the
/// attempt that never reached an outcome keeps its stop requested, never
/// confirmed.
#[test]
fn local_halt_request_left_by_a_crashed_supervisor_is_applied_by_the_next_write() {
    let f = Fixture::new();
    let (pid, _unblock) = crash_mid_session(&f, "block");
    let root = f.root();
    let left = statecraft_run::halt::queue(
        &f.home(),
        &f.project(),
        "halt",
        &statecraft_run::halt::Request {
            scopes: &[statecraft_run::halt::Scope::RunAdmission],
            operator: "carol",
            reason: "left behind",
            at: "2026-11-01T00:00:00Z",
        },
    )
    .unwrap();

    let out = f.cli(&[
        "halt", &root, "--scope", "dispatch", "dave", "second", "--json",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let report = json_naming::payload(&json(&out)).clone();
    assert_eq!(
        report["appliedFromQueue"][0]["detail"]["operator"], "carol",
        "{report}"
    );
    assert!(!left.exists(), "an applied request is removed");

    let listed = json(&f.cli(&["run", "list", &root, "--json"]));
    let listed = json_naming::payload(&listed);
    let scopes: Vec<_> = listed["halt"]["halted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| (h["scope"].clone(), h["operator"].clone()))
        .collect();
    assert_eq!(
        scopes,
        vec![
            ("run-admission".into(), "carol".into()),
            ("dispatch".into(), "dave".into()),
        ]
    );
    assert_eq!(
        listed["runs"][0]["attempts"][0]["stop"], "stop-requested",
        "{listed}"
    );
    release(&f, &pid);
}

/// An attempt no halt reaches is supervised and recorded as before: no halt
/// detail, no queue, and its own outcome.
#[test]
fn local_halt_absent_leaves_an_attempt_unchanged() {
    let f = Fixture::new();
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let entries = halt_entries(&f);
    let outcome = entry_at(&entries, |e| {
        e.subject == statecraft_run::session::OUTCOME_SUBJECT
            && e.kind == statecraft_run::record::Kind::Outcome
    });
    assert_eq!(entries[outcome].detail["outcome"], "completed");
    assert!(entries[outcome].detail.get("halt").is_none());
    assert!(
        entries
            .iter()
            .all(|e| e.kind != statecraft_run::record::Kind::Halt)
    );
    assert!(!statecraft_run::halt::requests_dir(&f.home(), &f.project()).exists());
}

// ---- Spec 048: an abort reaching a live supervisor (section 5, 2026-11-02) ----

/// Wait until the record holds a lease for the run, and return it with the
/// run's version: what a controller reads from `run events` before it acts.
fn wait_for_lease(f: &Fixture) -> (u64, u64) {
    let started = std::time::Instant::now();
    loop {
        let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
        let state = statecraft_run::operation::fold(&chain, RUN);
        if let Some(lease) = state.lease {
            return (lease.id, state.version);
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the supervisor never applied the queued lease: {:?}",
            f.order()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Section 3.1 end to end while a `run` holds the lock: the lease and the
/// abort are queued, the supervisor applies both by section 3.3's rules,
/// stop-requested precedes the attempt's `cancelled` outcome and
/// stop-confirmed follows it.
#[test]
fn run_operations_abort_of_a_live_attempt_is_queued_applied_by_its_supervisor_and_cancels_it() {
    use statecraft_run::record::Kind;
    let f = Fixture::new();
    let mut guard = run_until_blocked(&f, "block");
    let root = f.root();

    let out = f.cli(&["run", "lease", &root, RUN, "acquire", "ctl", "--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let queued = json_naming::payload(&json(&out)).clone();
    assert_eq!(queued["queued"], true, "{queued}");
    assert_eq!(queued["request"]["request"], "lease-acquire", "{queued}");
    let (lease, version) = wait_for_lease(&f);

    let out = f.cli(&[
        "run",
        "op",
        &root,
        RUN,
        "abort",
        "ctl",
        &lease.to_string(),
        "k-abort",
        &version.to_string(),
        "operator",
        "stop",
        "--json",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let queued = json_naming::payload(&json(&out)).clone();
    assert_eq!(queued["request"]["request"], "abort", "{queued}");
    let request = PathBuf::from(queued["file"].as_str().unwrap());
    assert!(request.starts_with(f.home().join("records")), "{queued}");
    assert!(!request.starts_with(f.project()));

    wait_for_launcher(&f, &mut guard);
    assert!(!request.exists(), "an applied request is removed");

    let entries = halt_entries(&f);
    let intent = entry_at(&entries, |e| {
        e.kind == Kind::Intent
            && e.subject == statecraft_run::operation::OPERATION_SUBJECT
            && e.idempotency_key.as_deref() == Some("k-abort")
    });
    let requested = entry_at(&entries, |e| {
        e.kind == Kind::Outcome
            && e.subject == statecraft_run::operation::OPERATION_SUBJECT
            && e.detail["result"] == "stop-requested"
    });
    let outcome = entry_at(&entries, |e| {
        e.kind == Kind::Outcome && e.subject == statecraft_run::session::OUTCOME_SUBJECT
    });
    let confirmed = entry_at(&entries, |e| {
        e.subject == statecraft_run::operation::STOP_CONFIRMED_SUBJECT
    });
    assert!(
        intent < requested && requested < outcome && outcome < confirmed,
        "{entries:?}"
    );
    assert_eq!(entries[outcome].detail["outcome"], "cancelled");
    assert_eq!(entries[outcome].detail["halt"]["abort"]["key"], "k-abort");

    // The same request again, now with the lock free, replays: nothing is
    // appended under a key the record holds.
    let before = halt_entries(&f).len();
    let again = f.cli(&[
        "run",
        "op",
        &root,
        RUN,
        "abort",
        "ctl",
        &lease.to_string(),
        "k-abort",
        &version.to_string(),
        "operator",
        "stop",
        "--json",
    ]);
    assert_eq!(code(&again), 0, "{}", text(&again));
    assert_eq!(json_naming::payload(&json(&again))["replayed"], true);
    assert_eq!(halt_entries(&f).len(), before);
}

/// A request no supervisor lived to apply is applied by the next `run op` or
/// `run lease`, under its lock, before its own write.
#[test]
fn run_operations_request_left_behind_is_applied_by_the_next_lease_verb() {
    let f = Fixture::new();
    let first = f.run();
    assert_eq!(code(&first), 0, "{}", text(&first));
    let request = statecraft_run::operation::queue(
        &f.home(),
        &f.project(),
        &statecraft_run::operation::Queued::LeaseAcquire {
            run_id: RUN.to_string(),
            controller: "left".to_string(),
            pid: std::process::id(),
            at: "2026-11-02T00:00:00Z".to_string(),
        },
    )
    .unwrap();
    let root = f.root();
    let out = f.cli(&["run", "lease", &root, RUN, "acquire", "left", "--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(
        !request.exists(),
        "the left request was applied and removed"
    );
    let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    let lease = statecraft_run::operation::fold(&chain, RUN)
        .lease
        .expect("a lease");
    assert_eq!(lease.controller, "left");
    assert_eq!(
        lease.at, "2026-11-02T00:00:00Z",
        "the queued request took it"
    );
}

// ---- Spec 053: operator input reaching a live supervisor (section 5, 2026-11-02) ----

/// The record's inputs, folded through the library.
fn inputs(f: &Fixture) -> Vec<statecraft_run::input::Input> {
    let (chain, _) = statecraft_run::record::Chain::open(&f.home(), &f.project()).unwrap();
    let fold = statecraft_run::input::fold(&chain);
    assert!(fold.defects.is_empty(), "{:?}", fold.defects);
    fold.inputs
}

/// Wait until the record's first input reaches `state`.
fn wait_for_input(f: &Fixture, state: statecraft_run::input::State) {
    let started = std::time::Instant::now();
    while inputs(f).first().map(|i| i.state) != Some(state) {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the supervisor never recorded the input {}: {:?}",
            state.word(),
            inputs(f)
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Release the blocked fake and wait for its supervisor to finish.
fn release_and_wait(f: &Fixture, guard: &mut Unblock) {
    std::fs::write(f.bin().join("release"), "").unwrap();
    let launcher = guard.launcher.as_mut().expect("a launcher");
    let started = std::time::Instant::now();
    while launcher.try_wait().unwrap().is_none() {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the attempt never ended: {:?}",
            f.order()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn note_args<'a>(root: &'a str, expires: &'a str) -> Vec<&'a str> {
    vec![
        "input",
        "note",
        root,
        RUN,
        "alice",
        "wrong module",
        expires,
        "the",
        "fix",
        "is",
        "in",
        "the",
        "parser",
        "--json",
    ]
}

/// V-1: a note sent while a `run` holds the lock is queued, recorded
/// `pending` by the supervisor and then placed (`delivered`), and the gate
/// returns it as context at the next governed call; the gate log's line is
/// recorded `acknowledged`, child-attested, and the input is on the attempt.
#[test]
fn operator_input_note_is_recorded_pending_delivered_and_returned_at_the_next_governed_call() {
    use statecraft_run::input::State;
    let f = Fixture::new();
    let mut guard = run_until_blocked(&f, "block");
    let root = f.root();

    let out = f.cli(&note_args(&root, "600"));
    assert_eq!(code(&out), 0, "{}", text(&out));
    let queued = json_naming::payload(&json(&out)).clone();
    assert_eq!(queued["queued"], true, "{queued}");
    let request = PathBuf::from(queued["file"].as_str().unwrap());
    assert!(request.starts_with(f.home().join("records")), "{queued}");
    assert!(!request.starts_with(f.project()));

    wait_for_input(&f, State::Delivered);
    assert!(!request.exists(), "a taken request is removed");
    let placed: Vec<_> = std::fs::read_dir(f.exchange_dir(1).join("notes"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(placed.len(), 1, "{placed:?}");
    assert!(placed[0].starts_with("input-000001."), "{placed:?}");
    assert!(
        !f.order().iter().any(|l| l.contains("sentinel-after")),
        "no governed call has run yet"
    );

    release_and_wait(&f, &mut guard);
    let gate_out = String::from_utf8(f.received("gate-stdout")).unwrap();
    assert!(gate_out.contains("the fix is in the parser"), "{gate_out}");
    assert!(gate_out.contains("additionalContext"), "{gate_out}");
    assert!(f.order().iter().any(|l| l == "gate sentinel-after exit=0"));

    let input = &inputs(&f)[0];
    assert_eq!(input.submission.author, "alice");
    assert_eq!(input.submission.reason, "wrong module");
    let states: Vec<_> = input.history.iter().map(|t| t.state).collect();
    assert_eq!(
        states,
        [State::Pending, State::Delivered, State::Acknowledged]
    );
    assert_eq!(
        input.history[2].attestation.as_deref(),
        Some(statecraft_run::input::CHILD_ATTESTED)
    );
    let entries = halt_entries(&f);
    let outcome = entry_at(&entries, |e| {
        e.kind == statecraft_run::record::Kind::Outcome
            && e.subject == statecraft_run::session::OUTCOME_SUBJECT
    });
    assert_eq!(entries[outcome].detail["outcome"], "completed");
    assert_eq!(
        entries[outcome].detail["halt"]["inputs"][0]["taken"]["id"],
        "input-000001"
    );
}

/// V-1: a note no governed call reads before its expiry is expired by the
/// supervisor and withdrawn, so the next call returns nothing.
#[test]
fn operator_input_note_no_call_reads_before_its_expiry_expires() {
    use statecraft_run::input::State;
    let f = Fixture::new();
    let mut guard = run_until_blocked(&f, "block");
    let root = f.root();
    let out = f.cli(&note_args(&root, "2"));
    assert_eq!(code(&out), 0, "{}", text(&out));

    wait_for_input(&f, State::Expired);
    release_and_wait(&f, &mut guard);
    let gate_out = String::from_utf8(f.received("gate-stdout")).unwrap();
    assert!(!gate_out.contains("the fix is in the parser"), "{gate_out}");
    let input = &inputs(&f)[0];
    let states: Vec<_> = input.history.iter().map(|t| t.state).collect();
    assert_eq!(states, [State::Pending, State::Delivered, State::Expired]);
    assert_eq!(
        input.history[2].why.as_deref(),
        Some(statecraft_run::input::EXPIRY_PASSED)
    );
    assert_eq!(
        std::fs::read_dir(f.exchange_dir(1).join("notes"))
            .unwrap()
            .count(),
        0,
        "an expired note is withdrawn"
    );
}

/// Section 3.3: the `abort` command during a live attempt is recorded, then
/// spec 048's abort with the input as its reason, and the attempt ends
/// cancelled.
#[test]
fn operator_input_abort_command_is_recorded_then_cancels_the_attempt_with_the_input_as_reason() {
    use statecraft_run::record::Kind;
    let f = Fixture::new();
    let mut guard = run_until_blocked(&f, "block");
    let root = f.root();
    let out = f.cli(&["run", "lease", &root, RUN, "acquire", "ctl", "--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let (lease, version) = wait_for_lease(&f);
    let (lease, version) = (lease.to_string(), version.to_string());
    let out = f.cli(&[
        "input",
        "command",
        &root,
        RUN,
        "ctl",
        &lease,
        "k-input",
        &version,
        "bob",
        "off track",
        "600",
        "abort",
        "--json",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert_eq!(json_naming::payload(&json(&out))["queued"], true);
    wait_for_launcher(&f, &mut guard);

    let entries = halt_entries(&f);
    let recorded = entry_at(&entries, |e| {
        e.subject == statecraft_run::input::INPUT_SUBJECT
    });
    let intent = entry_at(&entries, |e| {
        e.kind == Kind::Intent && e.idempotency_key.as_deref() == Some("k-input")
    });
    let outcome = entry_at(&entries, |e| {
        e.kind == Kind::Outcome && e.subject == statecraft_run::session::OUTCOME_SUBJECT
    });
    assert!(recorded < intent && intent < outcome, "{entries:?}");
    assert_eq!(
        entries[intent].detail["reason"],
        "operator input input-000001 from bob: off track"
    );
    assert_eq!(entries[outcome].detail["outcome"], "cancelled");
    let input = &inputs(&f)[0];
    assert_eq!(input.submission.body, "abort");
    assert_eq!(input.submission.author, "bob");
}

// ---------------------------------------------------------------------------
// Spec 080 section 3.1: the work order `run` records in the intent.
// ---------------------------------------------------------------------------

/// The run record, re-opened from disk.
fn chain(f: &Fixture) -> statecraft_run::record::Chain {
    statecraft_run::record::Chain::open(&f.home(), &f.project())
        .unwrap()
        .0
}

/// The intent of attempt `n` of the fixture's run, and its position.
fn attempt_intent(f: &Fixture, n: u32) -> Option<(usize, statecraft_run::Entry)> {
    chain(f).positioned_entries().into_iter().find(|(_, e)| {
        e.kind == statecraft_run::Kind::Intent
            && e.subject == statecraft_run::session::INTENT_SUBJECT
            && e.run_id == RUN
            && e.attempt == n
    })
}

fn run_with(f: &Fixture, flags: &[&str]) -> Output {
    let root = f.root();
    let mut args = vec!["run", root.as_str(), RUN];
    args.extend_from_slice(flags);
    args.push("--json");
    f.cli(&args)
}

/// What an answer carries beside its header, whichever exit it took.
fn answered(out: &Output) -> serde_json::Value {
    json_naming::payload(&json(out)).clone()
}

fn ratified_adapter() -> String {
    statecraft_adapter_claude_code::environment::declaration().name
}

#[test]
fn work_order_is_recorded_in_the_intent_with_its_defaults_before_any_effect() {
    let f = Fixture::new();
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));

    let (position, intent) = attempt_intent(&f, 1).expect("attempt 1 has an intent");
    let order = &intent.detail["workOrder"];
    assert_eq!(order["adapter"], ratified_adapter());
    assert_eq!(order["mode"], "worktree");
    assert_eq!(order["budgetSeconds"], 900);
    assert_eq!(order["questionExpirySeconds"], 1800);
    assert_eq!(order["review"], serde_json::json!(["acceptance"]));
    assert_eq!(order["operator"], "not-recorded");
    assert!(!order["host"].as_str().unwrap().is_empty(), "{order}");
    let recorded: statecraft_run::work_order::WorkOrder =
        serde_json::from_value(order.clone()).unwrap();
    assert_eq!(
        recorded.digest,
        statecraft_run::work_order::digest_of(&recorded)
    );
    // Beside the contract, in the same record.
    assert!(intent.detail.get("contract").is_some());
    // Nothing of attempt 1 precedes the record that holds the order.
    assert!(
        chain(&f)
            .positioned_entries()
            .iter()
            .all(|(p, e)| !(e.run_id == RUN && e.attempt == 1) || *p >= position)
    );
    // No later record carries an order.
    for (p, entry) in chain(&f).positioned_entries() {
        if p != position {
            assert!(entry.detail.get("workOrder").is_none(), "{entry:?}");
        }
    }

    // The outcome states the budget, the time used and the time waited.
    let outcome = chain(&f)
        .entries()
        .into_iter()
        .find(|e| {
            e.kind == statecraft_run::Kind::Outcome
                && e.subject == statecraft_run::session::OUTCOME_SUBJECT
                && e.attempt == 1
        })
        .unwrap();
    assert_eq!(outcome.detail["budget"]["seconds"], 900);
    assert_eq!(outcome.detail["budget"]["waitingSeconds"], 0);
    assert!(outcome.detail["budget"]["usedSeconds"].is_u64());

    // `run show` reads the order back from the record.
    let shown = f.cli(&["run", "show", &f.root(), RUN, "--json"]);
    assert_eq!(code(&shown), 0, "{}", text(&shown));
    let orders = &answered(&shown)["workOrders"];
    assert_eq!(orders[0]["attempt"], 1);
    assert_eq!(&orders[0]["workOrder"], order);
    let plain = f.cli(&["run", "show", &f.root(), RUN]);
    assert!(
        text(&plain).contains("attempt 1 work order adapter"),
        "{}",
        text(&plain)
    );
}

#[test]
fn work_order_flags_are_recorded_as_given() {
    let f = Fixture::new();
    let adapter = ratified_adapter();
    let out = run_with(
        &f,
        &[
            "--adapter",
            &adapter,
            "--mode",
            "worktree",
            "--budget",
            "2m",
            "--question-expiry",
            "90",
            "--check",
            "acceptance",
            "--operator",
            "ada",
        ],
    );
    assert_eq!(code(&out), 0, "{}", text(&out));
    let (_, intent) = attempt_intent(&f, 1).unwrap();
    let order = &intent.detail["workOrder"];
    assert_eq!(order["adapter"], adapter);
    assert_eq!(order["budgetSeconds"], 120);
    assert_eq!(order["questionExpirySeconds"], 90);
    assert_eq!(order["review"], serde_json::json!(["acceptance"]));
    assert_eq!(order["operator"], "ada");
}

/// Section 3.7: the budget replaces the fixed deadline. A session that never
/// ends is stopped when its budget is spent, and is `interrupted`.
///
/// The budget runs from the spawn, and one that ends before the startup
/// decision leaves an attempt that was never admitted, which is `refused`. How
/// long a start takes is the machine's, so whether it came in time is read from
/// the answer: a budget that was too short for it is asserted as that and
/// doubled, in a fixture of its own.
#[test]
fn work_order_budget_is_the_deadline_and_a_spent_budget_interrupts() {
    for seconds in [1_u64, 2, 4, 8, 16, 32] {
        let f = Fixture::new();
        f.mode("block");
        let began = std::time::Instant::now();
        let out = run_with(&f, &["--budget", &format!("{seconds}s")]);
        assert!(
            began.elapsed() < std::time::Duration::from_secs(120),
            "the default deadline of 900 seconds was not what stopped the session"
        );
        let answer = answered(&out);
        let outcome = chain(&f)
            .entries()
            .into_iter()
            .find(|e| {
                e.kind == statecraft_run::Kind::Outcome
                    && e.subject == statecraft_run::session::OUTCOME_SUBJECT
            })
            .unwrap();
        assert_eq!(outcome.detail["outcome"], answer["outcome"]);
        assert_eq!(outcome.detail["budget"]["seconds"], seconds);
        let admitted = answer["startup"]["admission"]
            .as_str()
            .is_some_and(|a| a.starts_with("admitted"));
        if admitted {
            assert_eq!(answer["outcome"], "interrupted", "{}", text(&out));
            return;
        }
        assert_eq!(answer["outcome"], "refused", "{}", text(&out));
    }
    panic!("no session started within 32 seconds of its spawn");
}

#[test]
fn work_order_refuses_a_choice_outside_its_rules_and_records_nothing() {
    let f = Fixture::new();
    let before = chain_bytes(&f);
    let cases: [(&[&str], &str); 6] = [
        (&["--adapter", "codex"], "adapter"),
        (&["--budget", "0"], "budgetSeconds"),
        (&["--budget", "86401"], "budgetSeconds"),
        (&["--question-expiry", "25h"], "questionExpirySeconds"),
        (&["--check", "independent-judge"], "review"),
        (&["--operator", " "], "operator"),
    ];
    for (flags, member) in cases {
        let out = run_with(&f, flags);
        assert_eq!(code(&out), 2, "{flags:?}: {}", text(&out));
        let v = answered(&out);
        assert_eq!(v["outcome"], "refused", "{flags:?}");
        assert_eq!(v["reason"], "work-order-refused", "{flags:?}");
        assert_eq!(v["member"], member, "{flags:?}");
    }
    // A value that is not a mode or a duration is usage, as an unknown flag is.
    for flags in [
        &["--mode", "plan"][..],
        &["--budget", "soon"],
        &["--question-expiry", "1d"],
        &["--operator"],
    ] {
        assert_eq!(code(&run_with(&f, flags)), 3, "{flags:?}");
    }
    assert_eq!(chain_bytes(&f), before, "a refusal appended to the record");
    assert!(attempt_intent(&f, 1).is_none());
    assert_eq!(f.launches(), 0);
}

/// Section 3.2 and spec 089 section 3.2: the adapter declares its tool
/// classes, so `ask` is held back by section 3.6's expiry rule instead. One
/// provider version is measured holding the default expiry, so the rule is
/// decided after the launch's version probe: this fixture's provider is not
/// that version, and the run is refused naming the version probed and both
/// numbers, with no attempt appended and no session started. An expiry no
/// measured version holds is still refused before anything is recorded.
#[test]
fn work_order_mode_ask_is_refused_for_a_provider_version_with_no_measured_hold() {
    let f = Fixture::new();
    let before = chain_bytes(&f);
    let over = run_with(&f, &["--mode", "ask", "--question-expiry", "2h"]);
    assert_eq!(code(&over), 2, "{}", text(&over));
    let v = answered(&over);
    assert_eq!(v["reason"], "work-order-refused");
    assert_eq!(v["member"], "questionExpirySeconds");
    let detail = v["detail"].as_str().unwrap();
    assert!(detail.contains("7200 seconds"), "{detail}");
    assert!(detail.contains("for 1830 seconds"), "{detail}");
    assert!(!detail.contains("  "), "{detail}");
    assert_eq!(chain_bytes(&f), before);

    let out = run_with(&f, &["--mode", "ask"]);
    assert_eq!(code(&out), 2, "{}", text(&out));
    let v = answered(&out);
    assert_eq!(v["outcome"], "refused");
    assert_eq!(v["reason"], "work-order-refused");
    assert_eq!(v["member"], "questionExpirySeconds");
    assert_eq!(v["hookHold"]["questionExpirySeconds"], 1800, "{v}");
    assert!(v["hookHold"]["measuredHoldSeconds"].is_null(), "{v}");
    for measured in [
        "2.1.337", "2.1.339", "2.1.340", "2.1.341", "2.1.345", "2.1.358",
    ] {
        assert_ne!(v["hookHold"]["providerVersion"], measured, "{v}");
    }
    assert!(attempt_intent(&f, 1).is_none());
    assert_eq!(f.launches(), 0);
}

/// Section 3.1: a retry is a new attempt under the run's order. It copies
/// the order into its own intent, and a different budget is a new run.
#[test]
fn work_order_retry_copies_the_runs_order_and_refuses_another_budget() {
    let f = Fixture::new();
    let first = run_with(&f, &["--budget", "300", "--operator", "ada"]);
    assert_eq!(code(&first), 0, "{}", text(&first));
    let (_, one) = attempt_intent(&f, 1).unwrap();

    let before = chain_bytes(&f);
    let other = run_with(&f, &["--budget", "301"]);
    assert_eq!(code(&other), 2, "{}", text(&other));
    let v = answered(&other);
    assert_eq!(v["reason"], "work-order-refused");
    assert_eq!(v["member"], "budgetSeconds");
    assert_eq!(chain_bytes(&f), before);
    assert!(attempt_intent(&f, 2).is_none());

    // No choice given: the second attempt's intent holds the run's order.
    let retry = f.run();
    assert!(code(&retry) <= 1, "{}", text(&retry));
    let (_, two) = attempt_intent(&f, 2).expect("the retry is attempt 2");
    assert_eq!(two.detail["workOrder"], one.detail["workOrder"]);
    assert_eq!(two.detail["workOrder"]["budgetSeconds"], 300);
    assert_eq!(two.detail["workOrder"]["operator"], "ada");
}

// ---------------------------------------------------------------------------
// Spec 080 sections 3.3 to 3.5: what `run` refuses that would ask, the open
// question `run show` and `run events` report, and `run answer`.
// ---------------------------------------------------------------------------

/// When the fixture's questions are raised, in seconds since the Unix epoch.
const RAISED: i64 = 1_793_000_000;

/// Record a held call of attempt `attempt` as a question, as a supervisor's
/// desk does, and return its identity.
fn raise_question(f: &Fixture, attempt: u32) -> String {
    let call = statecraft_run::question::HeldCall {
        call: format!("{}.42.1", "a".repeat(64)),
        call_digest: "a".repeat(64),
        tool_name: "Bash".into(),
        tool_use_id: "toolu_01".into(),
        input_digest: "b".repeat(64),
        input: r#"{"command":"cargo add serde"}"#.into(),
        input_truncated: false,
    };
    match statecraft_run::question::raise(&mut chain(f), RUN, attempt, &call, RAISED, 1800, "t1")
        .unwrap()
    {
        statecraft_run::question::Raise::Question(id) => id,
        statecraft_run::question::Raise::Defect(why) => panic!("{why}"),
    }
}

/// The CLI with its clock fixed `seconds` after [`RAISED`].
fn cli_at(f: &Fixture, seconds: i64, args: &[&str]) -> Output {
    let at = (RAISED + seconds).to_string();
    f.cli_with(args, &[("STATECRAFT_TEST_CLOCK", at.as_str())])
}

fn answer_args<'a>(root: &'a str, question: &'a str, decision: &'a str) -> Vec<&'a str> {
    vec![
        "run",
        "answer",
        root,
        RUN,
        question,
        decision,
        "ada",
        "the",
        "dependency",
        "is",
        "approved",
    ]
}

/// Commit `ask` as the project's `project.ask` member.
fn declare_ask(f: &Fixture, ask: serde_json::Value) {
    let path = f.project().join(".statecraft/environment.json");
    let mut declaration: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    declaration["project"]["ask"] = ask;
    std::fs::write(&path, serde_json::to_vec_pretty(&declaration).unwrap()).unwrap();
    f.git(&["add", "-A"]);
    f.git(&["commit", "--quiet", "-m", "ask paths"]);
}

/// Section 3.3: a project that declares ask paths is refused at dispatch,
/// since no boundary can hold a path read-only and lift it for one call, and
/// a malformed entry is refused and named. Nothing is recorded or launched.
#[test]
fn question_ask_paths_refuse_the_run_at_dispatch_and_record_nothing() {
    let f = Fixture::new();
    declare_ask(&f, serde_json::json!(["../Cargo.toml"]));
    let before = chain_bytes(&f);
    let out = f.run();
    assert_eq!(code(&out), 2, "{}", text(&out));
    let v = answered(&out);
    assert_eq!(v["reason"], "ask-paths-malformed", "{v}");
    assert!(
        v["detail"].as_str().unwrap().contains("../Cargo.toml"),
        "{v}"
    );

    declare_ask(&f, serde_json::json!(["Cargo.toml", ".github/**"]));
    let out = f.run();
    assert_eq!(code(&out), 2, "{}", text(&out));
    let v = answered(&out);
    assert_eq!(v["reason"], "boundary-unavailable", "{v}");
    assert!(v["detail"].as_str().unwrap().contains(".github/**"), "{v}");
    assert_eq!(chain_bytes(&f), before);
    assert!(attempt_intent(&f, 1).is_none());
    assert_eq!(f.launches(), 0);
}

/// Section 3.4: an open question is reported by `run show` and `run events`
/// with its age, as of the clock the verb reads.
#[test]
fn question_open_is_reported_by_run_show_and_run_events_with_its_age() {
    let f = Fixture::new();
    intent_only(&f);
    let id = raise_question(&f, 1);
    let root = f.root();

    let shown = cli_at(&f, 42, &["run", "show", &root, RUN, "--json"]);
    assert_eq!(code(&shown), 0, "{}", text(&shown));
    let open = &answered(&shown)["openQuestions"];
    assert_eq!(open[0]["id"], id.as_str(), "{open}");
    assert_eq!(open[0]["attempt"], 1);
    assert_eq!(open[0]["toolName"], "Bash");
    assert_eq!(open[0]["ageSeconds"], 42);
    let plain = cli_at(&f, 42, &["run", "show", &root, RUN]);
    assert!(
        text(&plain).contains(&format!("attempt 1 question {id} open 42s")),
        "{}",
        text(&plain)
    );

    let events = cli_at(&f, 60, &["run", "events", &root, RUN, "--json"]);
    assert_eq!(code(&events), 0, "{}", text(&events));
    let v = answered(&events);
    assert_eq!(v["openQuestions"][0]["id"], id.as_str(), "{v}");
    assert_eq!(v["openQuestions"][0]["ageSeconds"], 60);

    // Answered, it is no longer open.
    let out = cli_at(&f, 61, &answer_args(&root, &id, "allow"));
    assert_eq!(code(&out), 0, "{}", text(&out));
    let shown = cli_at(&f, 62, &["run", "show", &root, RUN, "--json"]);
    assert_eq!(answered(&shown)["openQuestions"], serde_json::json!([]));
}

/// Section 3.5: with no live supervisor, `run answer` records the answer
/// under the lock, naming the operator, the decision, the reason and the
/// note; a second answer to the same question, an unknown question and a
/// malformed command line append nothing.
#[test]
fn question_answer_is_recorded_once_and_a_second_is_refused() {
    use statecraft_run::question::{Decision, State};
    let f = Fixture::new();
    intent_only(&f);
    let id = raise_question(&f, 1);
    let root = f.root();

    let mut args = answer_args(&root, &id, "deny");
    args.extend(["--note", "use the vendored copy", "--json"]);
    let out = cli_at(&f, 5, &args);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let v = answered(&out);
    assert_eq!(v["queued"], false, "{v}");
    assert_eq!(v["answer"]["decision"], "deny");
    let folded = statecraft_run::question::fold(&chain(&f));
    let question = folded.get(&id).unwrap();
    assert_eq!(question.state, State::Denied);
    let answer = question.answer.as_ref().unwrap();
    assert_eq!(answer.decision, Decision::Deny);
    assert_eq!(answer.operator, "ada");
    assert_eq!(answer.reason, "the dependency is approved");
    assert_eq!(answer.note.as_deref(), Some("use the vendored copy"));

    let before = chain_bytes(&f);
    let mut again = answer_args(&root, &id, "allow");
    again.push("--json");
    let out = cli_at(&f, 6, &again);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert_eq!(answered(&out)["reason"], "question-not-open");
    let mut unknown = answer_args(&root, "question-000009", "allow");
    unknown.push("--json");
    let out = cli_at(&f, 6, &unknown);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert_eq!(answered(&out)["reason"], "question-not-open");
    for args in [
        vec!["run", "answer", &root, RUN, &id, "maybe", "ada", "why"],
        vec!["run", "answer", &root, RUN, &id, "allow", "ada"],
        vec![
            "run", "answer", &root, RUN, &id, "allow", "ada", "why", "--note",
        ],
        vec![
            "run", "answer", &root, RUN, &id, "allow", "ada", "why", "--note", "a", "b",
        ],
    ] {
        assert_eq!(code(&cli_at(&f, 6, &args)), 3, "{args:?}");
    }
    assert_eq!(chain_bytes(&f), before, "a refused answer appended");
}

/// Section 3.5: an answer naming an attempt that has ended is refused, and
/// appends nothing.
#[test]
fn question_answer_for_an_ended_attempt_is_refused_attempt_ended() {
    let f = Fixture::new();
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let id = raise_question(&f, 1);
    let before = chain_bytes(&f);
    let root = f.root();
    let mut args = answer_args(&root, &id, "allow");
    args.push("--json");
    let out = cli_at(&f, 5, &args);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert_eq!(answered(&out)["reason"], "attempt-ended");
    assert_eq!(chain_bytes(&f), before);
}

/// Section 3.5: while a live run holds the lock, an answer the record would
/// refuse is refused at once and nothing is queued for its supervisor.
#[test]
fn question_answer_while_a_run_is_live_is_decided_before_it_is_queued() {
    let f = Fixture::new();
    let mut guard = run_until_blocked(&f, "block");
    let root = f.root();
    let mut args = answer_args(&root, "question-000001", "allow");
    args.push("--json");
    let out = f.cli(&args);
    assert_eq!(code(&out), 2, "{}", text(&out));
    assert_eq!(answered(&out)["reason"], "question-not-open");
    let queued = statecraft_run::question::pending(&f.home(), &f.project()).unwrap();
    assert!(queued.requests.is_empty(), "{:?}", queued.requests);
    release_and_wait(&f, &mut guard);
}

/// The provider version measured holding the default question expiry
/// (section 3.6) and declared for a failed gate hook (spec 099 section 3.3),
/// so that `--mode ask` is dispatched.
const MEASURED_HOLD_VERSION: &str = "2.1.358 (Claude Code)";

/// An `ask` run whose session makes one governed call, a `Write` with tool
/// call identity `asked`, and whose terminal reports the denials `reported`
/// beside it. The call is held as a question; it is answered `deny` by an
/// operator through `run answer` while the run is live, and the run's answer
/// is returned once the attempt has ended, with the question's identity.
fn run_asking_with_one_denied_question(
    f: &Fixture,
    asked: &str,
    reported: &[&str],
) -> (Output, String) {
    std::fs::write(f.bin().join("version"), MEASURED_HOLD_VERSION).unwrap();
    f.mode("write-request-only");
    let request = serde_json::json!({
        "type": "assistant",
        "message": {"content": [{"type": "tool_use", "id": asked, "name": "Write",
            "input": {"file_path": "Cargo.toml", "content": "x"}}]}
    });
    std::fs::write(f.bin().join("write-request"), format!("{request}\n")).unwrap();
    // The recorded success, whose terminal reports the denials given.
    let native = f.bin().join("native.jsonl");
    let recorded = std::fs::read_to_string(&native).unwrap();
    let mut lines: Vec<String> = recorded.lines().map(str::to_string).collect();
    let mut terminal: serde_json::Value = serde_json::from_str(lines.last().unwrap()).unwrap();
    terminal["permission_denials"] = reported
        .iter()
        .map(|id| {
            serde_json::json!({"tool_name": "Write", "tool_use_id": id,
            "tool_input": {"file_path": "Cargo.toml", "content": "x"}})
        })
        .collect();
    *lines.last_mut().unwrap() = terminal.to_string();
    std::fs::write(&native, format!("{}\n", lines.join("\n"))).unwrap();

    let launcher = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(["run", &f.root(), RUN, "--mode", "ask", "--json"])
        .env_clear()
        .env("STATECRAFT_HOME", provider_token::with_token(f.home()))
        .env("STATECRAFT_NATIVE_ROOT", f.dir.path().join("native"))
        .env("HOME", f.dir.path())
        .env("PATH", format!("{}:/usr/bin:/bin", f.bin().display()))
        .env("USER", "fixture-operator")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Kills the launcher and the session's group if the test fails first.
    let mut guard = Unblock::new(f, Some(launcher));
    let started = std::time::Instant::now();
    let id = loop {
        let folded = statecraft_run::question::fold(&chain(f));
        if let Some(q) = folded
            .for_attempt(RUN, 1)
            .find(|q| q.state == statecraft_run::question::State::Open)
        {
            assert_eq!(q.call.tool_use_id, asked);
            break q.id.clone();
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the call was never held as a question: {:?}",
            f.order()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let root = f.root();
    let mut args = answer_args(&root, &id, "deny");
    args.extend(["--note", "not this dependency", "--json"]);
    let answer = f.cli(&args);
    assert_eq!(code(&answer), 0, "{}", text(&answer));
    let launcher = guard.launcher.take().expect("the launcher");
    let out = launcher.wait_with_output().unwrap();
    // The session has ended: nothing is left for the guard to stop.
    std::fs::write(f.bin().join("release"), "").unwrap();
    (out, id)
}

/// The record's entry of `kind` and `subject` for attempt 1 of the run.
fn attempt_entry(f: &Fixture, kind: statecraft_run::Kind, subject: &str) -> statecraft_run::Entry {
    chain(f)
        .entries()
        .into_iter()
        .find(|e| e.kind == kind && e.subject == subject && e.run_id == RUN && e.attempt == 1)
        .unwrap_or_else(|| panic!("no {subject} record for attempt 1"))
}

/// Section 3.5 and R-4 through the binary: a held call an operator denied
/// does not run, the session continues and completes, and the provider's
/// terminal reporting that one denial does not make the attempt `refused`.
/// The accounting lists the denial under `operatorDenials` and counts
/// nothing, the outcome record is `completed` beside the provider's denial,
/// and `accept` reads the attempt as completed, not refused.
#[test]
fn question_denied_by_its_operator_is_not_a_refusal_in_the_outcome_or_in_accept() {
    let f = Fixture::new();
    let (out, id) = run_asking_with_one_denied_question(&f, "toolu_denied", &["toolu_denied"]);
    assert!(code(&out) <= 1, "{}", text(&out));
    assert!(
        f.order().iter().any(|l| l == "gate toolu_denied exit=2"),
        "the denied call was not refused at the gate: {:?}",
        f.order()
    );

    let folded = statecraft_run::question::fold(&chain(&f));
    assert_eq!(
        folded.get(&id).unwrap().state,
        statecraft_run::question::State::Denied
    );
    let accounting = attempt_entry(
        &f,
        statecraft_run::Kind::Accounting,
        statecraft_run::session::ACCOUNTING_SUBJECT,
    );
    assert_eq!(accounting.detail["count"], 0, "{}", accounting.detail);
    let denials = &accounting.detail["operatorDenials"];
    assert_eq!(denials[0]["questionId"], id.as_str(), "{denials}");
    assert_eq!(denials[0]["toolUseId"], "toolu_denied", "{denials}");
    let outcome = attempt_entry(
        &f,
        statecraft_run::Kind::Outcome,
        statecraft_run::session::OUTCOME_SUBJECT,
    );
    let detail = &outcome.detail;
    assert_eq!(detail["outcome"], "completed", "{detail}");
    assert_eq!(detail["adapterClaimed"], "completed", "{detail}");
    assert_eq!(detail["refusals"], 0, "{detail}");
    assert_eq!(
        detail["execution"]["providerTerminal"]["permission_denials"][0]["tool_use_id"],
        "toolu_denied",
        "{detail}"
    );

    let accepted = f.cli(&["accept", &f.root(), RUN, "--json"]);
    let reading = answered(&accepted);
    // Read as a completed attempt: its candidate was built, and acceptance
    // went on to the suite, which this fixture's producer cannot run.
    assert_ne!(reading["reason"], "attempt-refused", "{reading}");
    assert_eq!(reading["candidate"]["state"], "committed", "{reading}");
    assert_eq!(
        reading["reason"]["reason"], "suite-did-not-run",
        "{reading}"
    );
}

/// Section 3.5, closed: a denial the provider reports that no operator
/// answered, beside one that an operator denied, is a refusal, and the
/// attempt is `refused` as it always was.
#[test]
fn question_denial_beside_a_denial_no_operator_answered_is_still_refused() {
    let f = Fixture::new();
    let (out, _) =
        run_asking_with_one_denied_question(&f, "toolu_denied", &["toolu_denied", "toolu_guard"]);
    assert!(code(&out) <= 1, "{}", text(&out));
    let accounting = attempt_entry(
        &f,
        statecraft_run::Kind::Accounting,
        statecraft_run::session::ACCOUNTING_SUBJECT,
    );
    assert_eq!(accounting.detail["count"], 1, "{}", accounting.detail);
    let outcome = attempt_entry(
        &f,
        statecraft_run::Kind::Outcome,
        statecraft_run::session::OUTCOME_SUBJECT,
    );
    assert_eq!(outcome.detail["outcome"], "refused", "{}", outcome.detail);
    let accepted = f.cli(&["accept", &f.root(), RUN, "--json"]);
    assert_eq!(answered(&accepted)["reason"], "attempt-refused");
}

/// Spec 097 R-4, R-5 and V-1 through the binary: a run started with a
/// caller's context and session metadata exports its run and attempt spans
/// under the caller's trace, the child observed the attempt span as its
/// TRACEPARENT, and no exported byte is the prompt or a token.
#[test]
fn a_configured_run_exports_its_spans_and_the_child_sees_the_attempt_span() {
    let f = Fixture::new();
    let (url, bodies) = otlp::receiver(200);
    otlp::configure(&f.home(), &url);
    let out = f.cli_with(
        &[
            "run",
            &f.root(),
            RUN,
            "--session-metadata",
            "team=infra",
            "--json",
        ],
        &[
            (
                "TRACEPARENT",
                &format!("00-{CALLER_TRACE}-{CALLER_SPAN}-01"),
            ),
            ("TRACESTATE", "vendor=x"),
        ],
    );
    assert_eq!(code(&out), 0, "{}", text(&out));
    let body = bodies
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap_or_else(|_| {
            panic!(
                "the run's spans were not sent: {}; chain: {}",
                text(&out),
                String::from_utf8_lossy(&chain_bytes(&f))
                    .lines()
                    .filter(|l| l.contains("prepare-workspace") || l.contains("\"attempt\""))
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        });
    let spans = otlp::spans(&body);
    let run = spans.iter().find(|s| s["name"] == "run").unwrap();
    let attempt = spans.iter().find(|s| s["name"] == "attempt").unwrap();
    assert!(
        spans.iter().all(|s| s["traceId"] == CALLER_TRACE),
        "{spans:?}"
    );
    assert_eq!(run["parentSpanId"], CALLER_SPAN);
    assert_eq!(attempt["parentSpanId"], run["spanId"]);
    assert_ne!(attempt["spanId"], run["spanId"]);
    assert_eq!(
        otlp::attribute(attempt, "statecraft.session.metadata.team"),
        Some("infra")
    );
    assert_eq!(otlp::attribute(attempt, "statecraft.run.id"), Some(RUN));

    let env = String::from_utf8(f.received("received-env")).unwrap();
    let traceparent = format!(
        "TRACEPARENT=00-{CALLER_TRACE}-{}-01",
        attempt["spanId"].as_str().unwrap()
    );
    assert!(env.lines().any(|l| l == traceparent), "{env}");
    assert!(env.lines().any(|l| l == "TRACESTATE=vendor=x"), "{env}");

    let sent = String::from_utf8_lossy(&body);
    let prompt = String::from_utf8(f.received("received-prompt")).unwrap();
    assert!(!prompt.trim().is_empty());
    assert!(!sent.contains(prompt.trim()), "the prompt was exported");
    assert!(!sent.contains(provider_token::FIXTURE_TOKEN));
    for line in env.lines() {
        let (name, value) = line.split_once('=').unwrap_or((line, ""));
        if (name.contains("TOKEN") || name.contains("NONCE")) && value.len() >= 8 {
            assert!(!sent.contains(value), "{name} was exported");
        }
    }
}

/// Spec 097 R-1: with no endpoint configured and no caller context, the
/// child receives no TRACEPARENT and the intent records no traceContext.
#[test]
fn an_unconfigured_run_has_no_trace_context() {
    let f = Fixture::new();
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let env = String::from_utf8(f.received("received-env")).unwrap();
    assert!(!env.lines().any(|l| l.starts_with("TRACEPARENT=")), "{env}");
    assert!(!String::from_utf8_lossy(&chain_bytes(&f)).contains("traceContext"));
}

/// Spec 097 I-1 and V-1: a receiver that refuses every request changes no
/// exit code and no record, and the refusal is one line on standard error.
#[test]
fn a_refused_export_changes_nothing_but_standard_error() {
    let f = Fixture::new();
    let (url, _bodies) = otlp::receiver(503);
    otlp::configure(&f.home(), &url);
    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|l| l.contains("span export"))
        .collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    assert!(lines[0].contains("127.0.0.1") && lines[0].contains("refused (HTTP 503)"));
    let chain = String::from_utf8_lossy(&chain_bytes(&f)).to_string();
    assert!(!chain.contains("HTTP 503") && !chain.contains("span export"));
    // The answer on standard output is JSON that does not mention the send.
    assert!(!String::from_utf8_lossy(&out.stdout).contains("span export"));
}

/// A stand-in provider for spec 095: the supervisor's gateway forwards to it
/// in a debug build (`STATECRAFT_TEST_GATEWAY_UPSTREAM`), and it answers each
/// request with a streamed message whose usage totals 110 tokens.
fn spend_limit_provider() -> (std::net::SocketAddr, std::sync::mpsc::Receiver<String>) {
    let events = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"model\":\"claude-opus-5-5\",",
        "\"usage\":{\"input_tokens\":60,\"cache_creation_input_tokens\":0,",
        "\"cache_read_input_tokens\":0,\"output_tokens\":1}}}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":50}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n",
    );
    stand_in_provider(format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{events}",
        events.len()
    ))
}

/// A stand-in provider that answers every request with `answer` and sends
/// each request's head on the channel.
fn stand_in_provider(answer: String) -> (std::net::SocketAddr, std::sync::mpsc::Receiver<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for connection in listener.incoming() {
            let Ok(mut connection) = connection else {
                return;
            };
            let mut head = Vec::new();
            let mut one = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                if connection.read(&mut one).unwrap_or(0) == 0 {
                    break;
                }
                head.push(one[0]);
            }
            let text = String::from_utf8_lossy(&head).into_owned();
            let length = text
                .to_ascii_lowercase()
                .lines()
                .find_map(|l| {
                    l.strip_prefix("content-length:")
                        .map(str::trim)
                        .map(String::from)
                })
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let mut body = vec![0u8; length];
            let _ = connection.read_exact(&mut body);
            let _ = connection.write_all(answer.as_bytes());
            if sender.send(text).is_err() {
                return;
            }
        }
    });
    (address, received)
}

/// The child's side: two requests to the gateway it was given, each status
/// written to its report, before the fake emits its session and blocks.
/// They are sent once the fake has emitted its init event, as a provider
/// makes its first API request inside its session, so the startup decision
/// is not what a spent limit cuts short.
const SPEND_LIMIT_CHILD: &str = r#"#!/bin/sh
(
  while ! /usr/bin/grep -q 'init emitted' "$PWD/.fixture-output/order" 2>/dev/null; do
    /bin/sleep 0.05
  done
  /bin/sleep 1
  for n in 1 2; do
    /usr/bin/curl -s -o /dev/null -w '%{http_code}\n' -X POST \
      -H "Authorization: Bearer $CLAUDE_CODE_OAUTH_TOKEN" \
      -H 'Content-Type: application/json' --data '{}' \
      "$ANTHROPIC_BASE_URL/v1/messages?beta=true"
  done
) &
"#;

/// Spec 095 R-3 and V-1, through the built binary: the first response spends
/// a token limit of 100, so the gateway refuses the second request with 429
/// and forwards nothing more, and the supervisor stops the session, which
/// would otherwise never end, as `interrupted` under `budget-tokens`.
#[test]
fn spend_limit_a_spent_token_limit_refuses_the_next_forward_and_interrupts() {
    if !Path::new("/usr/bin/curl").is_file() {
        eprintln!("skipped: /usr/bin/curl is absent");
        return;
    }
    let f = Fixture::new();
    f.mode("block");
    executable(&f.bin().join("hostile"), SPEND_LIMIT_CHILD);
    let (provider, received) = spend_limit_provider();
    let began = std::time::Instant::now();
    let root = f.root();
    let out = f.cli_with(
        &[
            "run",
            &root,
            RUN,
            "--budget-tokens",
            "100",
            "--budget-cost",
            "500",
            "--budget",
            "60",
            "--json",
        ],
        &[(
            "STATECRAFT_TEST_GATEWAY_UPSTREAM",
            provider.to_string().as_str(),
        )],
    );
    // The child saw its first request answered, and its second, if the
    // supervisor's stop had not already ended the child, refused: the stop
    // follows the limit at the next poll, so which comes first is a race.
    let report = String::from_utf8_lossy(&f.received("hostile-report")).into_owned();
    assert!(
        report == "200\n" || report == "200\n429\n",
        "{report:?} {} {:?} {}",
        String::from_utf8_lossy(&f.received("hostile-errors")),
        f.order(),
        text(&out)
    );
    // A one-minute time budget is the backstop: the token limit stopped it.
    assert!(
        began.elapsed() < std::time::Duration::from_secs(50),
        "the time budget, not the token limit, stopped the session"
    );
    assert_eq!(answered(&out)["outcome"], "interrupted", "{}", text(&out));
    // The provider received exactly one request, with the operator's token
    // in place of the attempt's and an unencoded response asked for.
    let forwarded = received.recv().unwrap();
    assert!(
        forwarded.starts_with("POST /v1/messages?beta=true "),
        "{forwarded}"
    );
    assert!(
        forwarded.contains("Accept-Encoding: identity\r\n"),
        "{forwarded}"
    );
    assert!(
        forwarded.contains(&format!("Bearer {}", provider_token::FIXTURE_TOKEN)),
        "the operator's token was not forwarded"
    );
    assert!(
        received
            .recv_timeout(std::time::Duration::from_millis(300))
            .is_err(),
        "a request reached the provider after the limit was spent"
    );

    let (_, intent) = attempt_intent(&f, 1).unwrap();
    assert_eq!(intent.detail["workOrder"]["budgetTokens"], 100);
    assert_eq!(
        intent.detail["workOrder"]["budgetCostMicroUsd"],
        500_000_000
    );
    assert_eq!(
        intent.detail["workOrder"]["priceCatalog"],
        statecraft_run::usage::identity()
    );
    let outcome = chain(&f)
        .entries()
        .into_iter()
        .find(|e| {
            e.kind == statecraft_run::Kind::Outcome
                && e.subject == statecraft_run::session::OUTCOME_SUBJECT
                && e.attempt == 1
        })
        .unwrap();
    assert_eq!(outcome.detail["outcome"], "interrupted");
    let usage = &outcome.detail["usage"];
    assert_eq!(usage["source"], "gateway", "{usage}");
    let model = &usage["models"]["claude-opus-5-5"];
    assert_eq!(model["requests"], 1, "{usage}");
    assert_eq!(model["inputTokens"], 60);
    assert_eq!(model["outputTokens"], 50);
    // Every request the child made after the limit was refused, unforwarded
    // (the provider check above). The gateway counts a refusal before it
    // answers, and the supervisor's stop can end the child before it writes
    // the `429` it was answered, so the child reports at most what the
    // gateway refused, and the gateway refused at most the one request the
    // child made after the limit.
    assert_refusals_bound(usage, &report, 1);
    assert_eq!(usage["incompleteRequests"], 0);
    assert_eq!(usage["cost"]["catalog"], statecraft_run::usage::identity());
    assert!(usage["cost"]["microUsd"].as_u64().unwrap() > 0, "{usage}");
    let limits = &outcome.detail["spendLimits"];
    assert_eq!(limits["budgetTokens"], 100, "{limits}");
    assert_eq!(limits["stop"]["guard"], "budget-tokens", "{limits}");
    assert_eq!(limits["stop"]["tokensAtLimit"], 110);
    assert_eq!(limits["stop"]["tokensAtStop"], 110);
    assert_eq!(limits["final"]["tokens"], 110);
    // The request in flight when the limit was reached is the overshoot.
    assert_eq!(limits["exceededBy"]["tokens"], 10);
    assert_eq!(f.launches(), 1);
}

/// Spec 095 section 3.4 and spec 114 section 3.1: every request after a
/// limit is spent is answered `429` and counted under `refusedRequests`. The
/// count is taken when the gateway refuses, before the answer is written, and
/// the supervisor stops the process group at its next poll, so a stop can
/// land after the count and before the child records the answer. What holds
/// regardless of that race: each `429` the child recorded was counted, and no
/// more were counted than the child made requests after the limit.
fn assert_refusals_bound(usage: &serde_json::Value, report: &str, after_limit: u64) {
    let refused = usage["refusedRequests"]
        .as_u64()
        .unwrap_or_else(|| panic!("refusedRequests is not a count: {usage}"));
    let seen = report.lines().filter(|l| *l == "429").count() as u64;
    assert!(
        seen <= refused && refused <= after_limit,
        "the child recorded {seen} 429s, the gateway counted {refused} refusals, \
         and the child made {after_limit} requests after the limit: {usage}"
    );
}

/// Spec 095 R-4: a limit on an attempt that would not pass through the
/// gateway is refused at dispatch naming the member; one that would is not.
#[test]
fn spend_limit_a_witnessed_or_route_less_attempt_with_a_limit_is_refused_at_dispatch() {
    use statecraft_cli::launch::spend_limits_refused;
    let order = |tokens: Option<u64>, cost: Option<u64>| {
        statecraft_run::work_order::resolve(
            &statecraft_run::work_order::Choices {
                budget_tokens: tokens,
                budget_cost_micro_usd: cost,
                ..statecraft_run::work_order::Choices::default()
            },
            &[ratified_adapter()],
            "host",
        )
        .unwrap()
    };
    for (o, member) in [
        (order(Some(10), None), "budgetTokens"),
        (order(None, Some(10)), "budgetCost"),
        (order(Some(10), Some(10)), "budgetTokens"),
    ] {
        for (witnessed, routed, configured, why) in [
            (true, true, true, "witnessed"),
            (false, false, true, "no gateway route"),
            (false, true, false, "no per-run provider configuration"),
        ] {
            let refused = spend_limits_refused(&o, witnessed, routed, configured)
                .unwrap_or_else(|| panic!("{member} {why}"));
            assert_eq!(refused.value["reason"], "work-order-refused");
            assert_eq!(refused.value["member"], member);
            let detail = refused.value["detail"].as_str().unwrap();
            assert!(detail.contains(why), "{detail}");
            assert!(detail.contains("cannot be counted"), "{detail}");
        }
        assert!(spend_limits_refused(&o, false, true, true).is_none());
    }
    // An order with no limit is never refused for its path.
    let plain = order(None, None);
    assert!(spend_limits_refused(&plain, true, false, false).is_none());
}

/// Spec 095 sections 3.4 and 3.5, through the built binary: a limit the
/// rules refuse, or an amount that does not read, refuses before anything
/// is recorded; and an attempt run with no limit records the gateway's
/// observation of its (here, absent) provider traffic.
#[test]
fn spend_limit_flags_are_read_and_refused_before_anything_is_recorded() {
    let f = Fixture::new();
    let before = chain_bytes(&f);
    for (flags, member) in [
        (&["--budget-tokens", "0"][..], "budgetTokens"),
        (&["--budget-tokens", "1000000001"][..], "budgetTokens"),
        (&["--budget-cost", "10000.000001"][..], "budgetCost"),
        (&["--budget-cost", "0"][..], "budgetCost"),
    ] {
        let out = run_with(&f, flags);
        assert_eq!(code(&out), 2, "{flags:?}: {}", text(&out));
        let v = answered(&out);
        assert_eq!(v["reason"], "work-order-refused", "{flags:?}");
        assert_eq!(v["member"], member, "{flags:?}");
    }
    for flags in [
        &["--budget-tokens", "many"][..],
        &["--budget-cost", "1.2345678"][..],
        &["--budget-cost", "-1"][..],
    ] {
        let out = run_with(&f, flags);
        assert_eq!(code(&out), 3, "{flags:?}: {}", text(&out));
    }
    assert_eq!(
        chain_bytes(&f),
        before,
        "a refused limit recorded something"
    );
    assert_eq!(f.launches(), 0);

    let out = f.run();
    assert_eq!(code(&out), 0, "{}", text(&out));
    let outcome = chain(&f)
        .entries()
        .into_iter()
        .find(|e| {
            e.kind == statecraft_run::Kind::Outcome
                && e.subject == statecraft_run::session::OUTCOME_SUBJECT
                && e.attempt == 1
        })
        .unwrap();
    let usage = &outcome.detail["usage"];
    assert_eq!(usage["source"], "gateway", "{usage}");
    assert_eq!(usage["models"], serde_json::json!({}));
    assert!(outcome.detail.get("spendLimits").is_none());
}

/// Spec 114 R-1, R-2 and V-1, through the built binary: under a token limit
/// the child's request to a path the gateway cannot count is answered 403
/// and never forwarded, and its usage-path request, answered with a
/// content-encoded body the gateway cannot read, spends the limit: the
/// next request is refused 429, and the supervisor stops the session, which
/// would otherwise never end, as `interrupted` under `budget-unreadable`.
#[test]
fn fail_closed_an_unreadable_response_under_a_token_limit_interrupts() {
    if !Path::new("/usr/bin/curl").is_file() {
        eprintln!("skipped: /usr/bin/curl is absent");
        return;
    }
    const CHILD: &str = r#"#!/bin/sh
(
  while ! /usr/bin/grep -q 'init emitted' "$PWD/.fixture-output/order" 2>/dev/null; do
    /bin/sleep 0.05
  done
  /bin/sleep 1
  for path in /v1/messages/batches '/v1/messages?beta=true' '/v1/messages?beta=true'; do
    /usr/bin/curl -s -o /dev/null -w '%{http_code}\n' -X POST \
      -H "Authorization: Bearer $CLAUDE_CODE_OAUTH_TOKEN" \
      -H 'Content-Type: application/json' --data '{}' \
      "$ANTHROPIC_BASE_URL$path"
  done
) &
"#;
    let f = Fixture::new();
    f.mode("block");
    executable(&f.bin().join("hostile"), CHILD);
    let (provider, received) = stand_in_provider(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Encoding: gzip\r\nContent-Length: 4\r\n\r\nzzzz"
            .to_string(),
    );
    let began = std::time::Instant::now();
    let root = f.root();
    let out = f.cli_with(
        &[
            "run",
            &root,
            RUN,
            "--budget-tokens",
            "1000000",
            "--budget",
            "60",
            "--json",
        ],
        &[(
            "STATECRAFT_TEST_GATEWAY_UPSTREAM",
            provider.to_string().as_str(),
        )],
    );
    let report = String::from_utf8_lossy(&f.received("hostile-report")).into_owned();
    // The unreadable answer spends the limit when its head arrives, so the stop
    // can end the child before its line for that answer, or for the next. What
    // was forwarded and why the session stopped is read from the record below.
    assert!(
        ["403\n", "403\n200\n", "403\n200\n429\n"].contains(&report.as_str()),
        "{report:?} {}",
        text(&out)
    );
    assert!(
        began.elapsed() < std::time::Duration::from_secs(50),
        "the time budget, not the unreadable response, stopped the session"
    );
    assert_eq!(answered(&out)["outcome"], "interrupted", "{}", text(&out));
    // The provider received the one countable request and nothing else.
    let forwarded = received.recv().unwrap();
    assert!(
        forwarded.starts_with("POST /v1/messages?beta=true "),
        "{forwarded}"
    );
    assert!(
        received
            .recv_timeout(std::time::Duration::from_millis(300))
            .is_err(),
        "a request reached the provider that the limit should have refused"
    );
    let outcome = chain(&f)
        .entries()
        .into_iter()
        .find(|e| {
            e.kind == statecraft_run::Kind::Outcome
                && e.subject == statecraft_run::session::OUTCOME_SUBJECT
                && e.attempt == 1
        })
        .unwrap();
    assert_eq!(outcome.detail["outcome"], "interrupted");
    let usage = &outcome.detail["usage"];
    assert_eq!(usage["unreadableRequests"], 1, "{usage}");
    assert_eq!(
        usage["uncountedRequests"]["POST /v1/messages/batches"], 1,
        "{usage}"
    );
    // As in the token-limit test above: the stop can end the child between
    // the gateway's refusal and the child's line for it.
    assert_refusals_bound(usage, &report, 1);
    let limits = &outcome.detail["spendLimits"];
    assert_eq!(limits["stop"]["guard"], "budget-unreadable", "{limits}");
    // No token reaches the record.
    let record = outcome.detail.to_string();
    assert!(!record.contains(provider_token::FIXTURE_TOKEN), "{record}");
    assert!(!record.contains("statecraft-attempt-"), "{record}");
    assert_eq!(f.launches(), 1);
}
