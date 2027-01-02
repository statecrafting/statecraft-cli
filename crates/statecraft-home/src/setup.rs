//! Repository setup profiles.
//!
//! Spec 002 section 5, 2026-09-24, the setup-profile entry (adopted with owner
//! decisions S-0 to S-5). A profile is `(id, revision)`, content-addressed: its
//! identity is a digest over its template files and its static policy, so a
//! changed byte is a different revision. One profile is registered,
//! `github-actions-rust`, and it is a closed value of this module: there is no
//! plugin loading and no template language beyond named parameter
//! substitution.
//!
//! A profile renders **committed repository files**. It composes with the
//! governance producer's output and never widens it; the producer still
//! returns governance starter content only.
//!
//! What this module decides, and the flow performs:
//!
//! - the **plan**: each file's intended bytes and digest, its role, whether it
//!   is in the authority set, the three-digest reconciliation against the
//!   manifest and the disk, prerequisites with their observed state, the
//!   command selections, the remote obligations, and a **plan identity**;
//! - the **apply**: a resume record written before the first write, each file
//!   written through the caller's observed writer, `.intended` copies for a
//!   customized file, and the manifest entries, which the flow writes last;
//! - the **six results**, reported separately, and the read-only remote
//!   verification `doctor --remote` asks for.

use serde::{Deserialize, Serialize};
use spec_spine_core::types::yaml::{self, YamlValue};
use statecraft_environment::digest::digest_bytes;
use statecraft_environment::manifest::{
    Class, Entry, Manifest, SetupSelection, Source, SourceKind,
};
use std::collections::BTreeMap;
use std::path::Path;

/// The one registered profile.
pub const PROFILE_ID: &str = "github-actions-rust";
/// Its revision.
pub const REVISION: u32 = 56;
/// The revisions this binary renders: a closed list, which always holds the
/// newest (spec 143 section 3.2). A revision joins it only by a change that
/// carries that revision's templates and every rule whose outcome depends on
/// the revision; the retained revision 34 workflow alone does not make
/// revision 34 renderable. The owner keeps no older revision renderable
/// (spec 143 section 5, 2026-12-10), so the list is the newest alone.
pub const RENDERABLE: [u32; 1] = [REVISION];

/// Why this binary does not render the revision a repository declares (spec
/// 143 section 3.3), with the message its refusal carries. Each is a refusal
/// of `init plan` and `init apply`, exit 2, before any write; `env upgrade`
/// refuses only the first (section 3.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unrenderable {
    /// The declared revision is newer than any this binary renders.
    Newer {
        /// The revision the manifest records.
        declared: u32,
    },
    /// The declared revision is older and not on [`RENDERABLE`].
    NotRetained {
        /// The revision the manifest records.
        declared: u32,
    },
    /// The revision is on the list and the identity this binary computes for
    /// it is not the recorded one: the bytes are not the ones the repository
    /// adopted.
    Identity {
        /// The revision the manifest records.
        declared: u32,
        /// The identity the manifest records with it.
        recorded: String,
        /// The identity this binary computes for that revision.
        computed: String,
    },
}

impl Unrenderable {
    /// The refusal, naming the recorded revision, the newest this binary
    /// renders and `env upgrade` for the target at `root`.
    pub fn message(&self, root: &Path) -> String {
        let upgrade = format!("env upgrade {}", root.display());
        match self {
            Unrenderable::Newer { declared } => format!(
                "the repository declares profile revision {declared}; this binary renders at most {REVISION}: upgrade statecraft-cli, or run {upgrade} with a binary that renders {declared} or later"
            ),
            Unrenderable::NotRetained { declared } => format!(
                "the repository declares profile revision {declared}; this binary renders only revision {}: run {upgrade} to move to {REVISION}, or use a statecraft-cli that renders {declared}",
                RENDERABLE.map(|r| r.to_string()).join(", ")
            ),
            Unrenderable::Identity {
                declared,
                recorded,
                computed,
            } => format!(
                "the repository declares profile revision {declared} with identity {recorded}; this binary renders {declared} as {computed}: run {upgrade} to re-record it"
            ),
        }
    }
}

/// What `env upgrade` finds for the recorded setup selection (spec 143
/// section 3.4). It renders only the newest revision, so it is available
/// whatever revision is recorded, one this binary cannot render included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpgradeState {
    /// The manifest records no selection of this profile: nothing to move.
    NotSelected,
    /// The recorded revision is the newest and its identity reproduces:
    /// nothing to do for the profile.
    Current,
    /// The recorded revision is newer than this binary renders: refused.
    Newer(Unrenderable),
    /// A move to the newest revision is due.
    Due {
        /// The recorded revision.
        from: u32,
        /// The newest revision this binary renders.
        to: u32,
    },
}

/// Read what `env upgrade` has to do for `recorded`.
pub fn upgrade_state(recorded: Option<&SetupSelection>) -> UpgradeState {
    let Some(selection) = recorded.filter(|s| s.profile == PROFILE_ID) else {
        return UpgradeState::NotSelected;
    };
    if selection.revision > REVISION {
        return UpgradeState::Newer(Unrenderable::Newer {
            declared: selection.revision,
        });
    }
    if selection.revision == REVISION && selection.identity == Profile::registered().identity() {
        return UpgradeState::Current;
    }
    UpgradeState::Due {
        from: selection.revision,
        to: REVISION,
    }
}

/// The obligation lines of each revision an upgrade from `from` passes over
/// (spec 143 section 3.4): every line of [`remote_obligations`] that names a
/// revision after `from`, up to the newest.
pub fn obligations_passed_over(from: u32) -> Vec<String> {
    remote_obligations()
        .into_iter()
        .filter(|line| {
            line.strip_prefix("revision ")
                .and_then(|rest| rest.split_once(':'))
                .and_then(|(n, _)| n.parse::<u32>().ok())
                .is_some_and(|n| n > from && n <= REVISION)
        })
        .collect()
}
/// Where the rendered policy document lives in the target.
pub const POLICY_PATH: &str = ".statecraft/setup/github-actions-rust.json";
/// The resume record, under the project's runtime state.
pub const RESUME_PATH: &str = ".statecraft/state/setup/apply.json";
/// Where a customized file's intended bytes are left for a manual merge.
pub const INTENDED_DIR: &str = ".statecraft/state/setup";
/// The credential the reviewer falls back to, by name. Its value is never read
/// here.
pub const CREDENTIAL: &str = "CLAUDE_CODE_OAUTH_TOKEN";
/// The credential the reviewer prefers when it is set (revision 8), by name.
pub const PREFERRED_CREDENTIAL: &str = "ANTHROPIC_API_KEY";
/// The command an operator runs to set it.
pub const CREDENTIAL_COMMAND: &str = "gh secret set CLAUDE_CODE_OAUTH_TOKEN";
/// The protected Environment an owner exception is approved on (decision S-1;
/// from revision 2 also for a pull request whose review returned `findings`).
pub const EXCEPTION_ENVIRONMENT: &str = "statecraft-review-exception";
/// The GitHub App that must report `ci-gate` (GitHub Actions), so a status any
/// token posts does not satisfy the required check (revision 2, item 3).
pub const GATE_APP_ID: u64 = 15368;
/// The reviewer CLI, pinned by exact version.
pub const REVIEW_TOOL: &str = "claude-code";
/// Its version.
pub const REVIEW_TOOL_VERSION: &str = "2.1.116";
/// The source identity prefix a profile's manifest entries carry.
pub const SOURCE_PREFIX: &str = "statecraft-setup:";
/// The one repository-local spec-spine the profile installs, relative to the
/// project root. The rendered commands and the resolver (spec 029 section 3.2,
/// candidate 4) consume this declaration rather than restating the path.
pub const ENGINE: &str = ".bin/spec-spine";
/// The ignore fragment the profile adds to the governance one.
pub const IGNORE_FRAGMENT: &str =
    "# The repository-local spec-spine the setup profile installs.\n.tooling/\n.bin/\n";
/// The visible skip classes, non-blocking for ordinary pull requests (S-2).
pub const SKIP_CLASSES: [&str; 5] = ["draft", "fork", "dependabot", "oversized", "transient"];
/// The places a CODEOWNERS file is read from; one existing anywhere is the
/// user's and none is rendered.
pub const CODEOWNERS_LOCATIONS: [&str; 3] = [".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"];

/// The authored-content script a revision-3 project ran when it was
/// executable; the upgrade to revision 4 declares it when it exists.
pub const AUTHORED_CONTENT_SCRIPT: &str = "scripts/check-authored-content.sh";
/// The revision that made the authored-content script a declared parameter.
const AUTHORED_CONTENT_DECLARED_SINCE: u32 = 4;

/// Revision 12 (spec 024): the added-line backstop an absent
/// `review.diff_cap` renders, the maximum; the token budget below is the cap.
const DEFAULT_DIFF_CAP: u64 = MAX_DIFF_CAP;
const MAX_DIFF_CAP: u64 = 20000;
/// Revision 12 (spec 024): the reviewer model's context window, in estimated
/// tokens; half of it is one call's diff budget.
const DEFAULT_CONTEXT_TOKENS: u64 = 200_000;
const CONTEXT_TOKENS_RANGE: (u64, u64) = (16_000, 2_000_000);
/// The cost budget, as the most reviewer calls one pull request may take.
const DEFAULT_MAX_CALLS: u64 = 4;
const MAX_CALLS_RANGE: (u64, u64) = (1, 16);
/// The estimated tokens the deletion list may take before it is truncated.
const DEFAULT_DELETION_CAP: u64 = 20_000;
const DELETION_CAP_RANGE: (u64, u64) = (1_000, 200_000);
const DEFAULT_RELEASE_PATTERN: &str = "release/*";
/// Revision 17 (spec 041 section 3.1): the governance documents every review
/// reads from the base commit, recorded as absent when a base lacks one.
/// Revision 23 (spec 056 section 3.1) adds the managed review guide and the
/// repository's own `REVIEW.md`, in this order.
pub const DEFAULT_CONTEXT_PATHS: [&str; 6] = [
    "AGENTS.md",
    ".statecraft/AGENTS.md",
    GUIDE_PATH,
    "REVIEW.md",
    "standards/spec/constitution.md",
    "standards/spec/contract.md",
];
/// Revision 23 (spec 056 section 3.1): where the managed review guide is
/// rendered. The reviewer's contract, identical in every target.
pub const GUIDE_PATH: &str = ".statecraft/REVIEW.md";
/// The most additional paths `review.context_paths` may select.
pub const MAX_CONTEXT_PATHS: usize = 32;
/// Where a declared extra required job's reusable workflow lives (revision
/// 7): GitHub calls a reusable workflow only from this directory, never from
/// a subdirectory of it.
const WORKFLOW_DIR: &str = ".github/workflows/";
/// The revision whose supply-chain job needs a committed `deny.toml` (spec
/// 044).
pub const SUPPLY_CHAIN_SINCE: u32 = 22;
/// The revision whose push to the default branch, where the merge queue is
/// required, runs only the cache steps and ci-gate (spec 067).
pub const POST_MERGE_SINCE: u32 = 24;
/// The input a declared extra job's or an external code selection's reusable
/// workflow declares, so it can skip its expensive steps on a post-merge push
/// (spec 067 section 3.4).
pub const POST_MERGE_INPUT: &str = "post_merge";
/// The revision whose managed code job can free runner disk before it builds
/// (spec 069).
pub const FREE_DISK_SINCE: u32 = 25;
/// The revision whose review findings carry a severity, a category and an id,
/// and whose answered low findings need no owner exception (spec 068).
pub const ANSWERED_SINCE: u32 = 26;
/// The revision whose policy-isolation guard ignores a Cargo.toml or
/// Cargo.lock that changes only workspace package versions (spec 071).
pub const VERSION_ONLY_SINCE: u32 = 27;
/// The revision whose policy-isolation guard ignores a self-pinned
/// spec-spine.toml and the spec.md that owns a changed policy file, and whose
/// remote obligations no longer ask for branches up to date (spec 072).
pub const OWNING_SPEC_SINCE: u32 = 28;
/// The revision whose policy-isolation guard ignores a new workspace crate
/// that adds no dependency: its Cargo.toml and its sourceless Cargo.lock
/// entry (spec 073).
pub const NEW_CRATE_SINCE: u32 = 29;
/// The revision whose pinned tool downloads retry a transient failure
/// (spec 076).
pub const PINNED_FETCH_SINCE: u32 = 30;
/// The one function every pinned download of the managed workflow goes
/// through (spec 076 section 3.1): `fetch <file> <url> <sha256>` into the
/// step's `$dir`. Rendered into each downloading step at the indentation of
/// a step's `run:` block, without a trailing newline.
pub const PINNED_FETCH: &str = r#"          # Revision 30 (spec 076): at most five attempts; a transport failure and a
          # 408, 429, 5xx or 6xx answer are retried, any other fails at once; the
          # digest is verified once, after the attempt that succeeded.
          fetch() {
            n=1
            while :; do
              rc=0
              code="$(curl --proto '=https' --tlsv1.2 -sSL --connect-timeout 30 --max-time 300 -o "$dir/$1" -w '%{http_code}' "$2")" || rc=$?
              case "$rc:$code" in
                0:2??) break ;;
                0:408 | 0:429 | 0:5?? | 0:6??) why="HTTP $code" ;;
                0:*)
                  rm -f "$dir/$1"
                  echo "fetch: $2 answered HTTP $code, which is not retried" >&2
                  return 1 ;;
                5:* | 6:* | 7:* | 18:* | 28:* | 35:* | 52:* | 55:* | 56:* | 92:*) why="curl exit $rc" ;;
                *)
                  rm -f "$dir/$1"
                  echo "fetch: $2 failed with curl exit $rc, which is not retried" >&2
                  return 1 ;;
              esac
              rm -f "$dir/$1"
              if [ "$n" -ge 5 ]; then
                echo "fetch: $2 failed on attempt 5 of 5 with $why" >&2
                return 1
              fi
              pause=$((5 << (n - 1)))
              echo "fetch: $2: $why on attempt $n of 5; retrying in ${pause}s" >&2
              sleep "$pause"
              n=$((n + 1))
            done
            echo "$3  $dir/$1" | sha256sum -c -
          }"#;
/// The revision whose policy-isolation guard reads the derived directory
/// from `spec-spine.toml` at the merge base (spec 077).
pub const DERIVED_DIR_SINCE: u32 = 31;
/// The revision whose policy-isolation guard admits the territory of a
/// ratified move (spec 079).
pub const RATIFIED_MOVE_SINCE: u32 = 32;
/// The revision whose managed jobs run on the runner the project declares
/// (spec 086).
pub const RUNNER_SINCE: u32 = 33;
/// The revision whose AI review names the changed paths it is not shown, and
/// whose default `review.exclude` is the derived directory the target
/// declares (spec 088).
pub const DECLARED_EXCLUDE_SINCE: u32 = 34;
/// spec-spine's own default derived directory: what a target declares when
/// its `spec-spine.toml` names none (spec 088 section 3.4).
const SPINE_DEFAULT_DERIVED: &str = ".derived";
/// The revision whose pinned tools are the build for the runner's machine,
/// Linux x86_64 or aarch64 (spec 110).
pub const RUNNER_ARCH_SINCE: u32 = 35;
/// The revision whose rendered scripts have no pipe whose reader stops before
/// its writer is done, so none reports a write error (spec 113).
pub const DRAINED_PIPES_SINCE: u32 = 36;
/// The revision whose aggregate gate admits an approved owner exception only
/// with an SSH signature, by a key the policy at the base pins, over the pull
/// request and its head (spec 119).
pub const OWNER_SIGNATURE_SINCE: u32 = 37;
/// The revision whose aggregate gate reads a move of a spec's `implementation`
/// to `complete` from the two trees and, under the completion policy `owner`
/// read at the base (spec 085), requires the owner exception for it (spec
/// 133).
pub const COMPLETION_RULE_SINCE: u32 = 38;
/// The revision whose aggregate gate, under the completion policy `delivery`,
/// requires the owner exception for a move to `complete` unless the candidate
/// has the shape of `land open`'s completion commit (spec 134).
pub const DELIVERY_SHAPE_SINCE: u32 = 39;
/// The revision whose setup parameter `ci.supply_chain` selects the cargo
/// supply-chain job, a project-owned workflow behind it, or none (spec 140).
pub const SUPPLY_CHAIN_SELECTION_SINCE: u32 = 40;
/// What the `none` job writes to its summary and, without the list marker,
/// prints to its log (spec 140 section 3.4).
pub const SUPPLY_CHAIN_OFF: &str = "supply-chain: off (ci.supply_chain is none)";
/// The one line a plan reports when `ci.supply_chain` is `cargo` and the
/// target has no `Cargo.toml` at its root (spec 140 section 5, the owner's
/// decision of 2026-12-10). A note only: it withholds nothing and selects
/// nothing.
pub const SUPPLY_CHAIN_CARGO_NOTE: &str = "ci.supply_chain is cargo and the target has no Cargo.toml at its root; the supply-chain job will fail";
/// What the owner act rests on per GitHub plan and visibility, as every
/// plan of this profile prints it after the prerequisites (spec 167 section
/// 3.5). It performs no remote read: `doctor --remote` names the tier.
pub const GUARD_BLOCK: &str = concat!(
    "guard      what the owner act rests on depends on the GitHub plan and visibility\n",
    "             enforced     public, or private on Enterprise Cloud: required checks, code owners, Environment reviewer, signature\n",
    "             signature    private on Pro or Team: required checks, code owners, signature; the Environment approval asks no one\n",
    "             report-only  private on GitHub Free: nothing can require a check; the profile can only report\n",
    "             run `statecraft doctor --remote` after adoption to learn this repository's tier\n",
);

/// The revision from which `governance.owner_signers` is a prerequisite of
/// the profile, an entry may be marked [`VERIFY_REQUIRED`], and the aggregate
/// gate reads a security-key signature's flags itself (spec 141).
pub const OWNER_SIGNERS_REQUIRED_SINCE: u32 = 41;
/// The revision whose managed review guide says the base text of a changed
/// file is not evidence against the change, and how a claim about state
/// outside the repository is reported (spec 142).
pub const REVIEW_BASE_TEXT_SINCE: u32 = 42;
/// The revision whose setup parameter `governance.extra_checks` names
/// read-only spec-spine checks the managed governance job runs after its
/// own, from a closed list of verbs with closed arguments (spec 144).
pub const EXTRA_CHECKS_SINCE: u32 = 43;
/// The revision from which the AI review also excludes, read at the base, the
/// derived directory and each reference export output a required `reference
/// check` verifies (spec 145).
pub const REVIEW_DERIVED_EXCLUSIONS_SINCE: u32 = 44;
/// The revision from which a changed path a draft spec owns only by
/// `extends` fails the ratification check only when the same change also
/// changes that draft's spec.md (spec 158).
pub const DRAFT_EXTENDS_SINCE: u32 = 45;
/// The revision whose setup parameter `ci.code.environment` renders a check
/// of the runner's TCP listeners before the code job builds, and its
/// failure-only repeat (spec 159).
pub const RUNNER_ENVIRONMENT_SINCE: u32 = 46;
/// The revision whose aggregate gate reads the completion policy `review`,
/// under which a move to `complete` needs the owner exception unless the AI
/// review returned no-findings, and holds a change of the policy to anything
/// but `owner` to the owner (spec 166).
pub const REVIEW_COMPLETION_SINCE: u32 = 47;
/// The revision requiring the signed owner exception for oversized and
/// transient unread reviews, on pull requests and in the merge queue (spec 173).
pub const UNREAD_REVIEW_SINCE: u32 = 48;
/// The revision whose jobs take their tools and those tools' configuration
/// from the base or a verified release, and treat the candidate as data.
pub const BASE_TOOLS_SINCE: u32 = 49;
/// The revision whose aggregate gate also admits the owner's act by a
/// content-bound version 2 statement, read from a statecraft-owner-act check
/// run on the head or from a comment, and whose gate job reads checks (spec
/// 169).
pub const OWNER_ACT_V2_SINCE: u32 = 50;
/// The revision whose AI review may leave out the files a declared comparison
/// tool labels mechanical on a version bump (spec 196).
pub const BUMP_LABELS_SINCE: u32 = 51;
/// The revision whose review keeps that tool's notes in its record and says in
/// its comment and its check what a version bump left out (spec 205).
pub const BUMP_VERDICT_SINCE: u32 = 52;
/// The revision whose aggregate gate asks the owner exception for a change to
/// an approved spec's text (spec 206).
pub const APPROVED_TEXT_SINCE: u32 = 53;
/// The revision whose runners judge with a verified release of spec-spine or
/// fail (spec 207).
pub const VERIFIED_ENGINE_SINCE: u32 = 54;
/// The revision whose AI review is told which owner acts the gate requires
/// (spec 215).
pub const OWNER_ACTS_SINCE: u32 = 55;
/// The revision whose CI jobs end by a time limit (spec 220).
pub const JOB_LIMITS_SINCE: u32 = 56;
/// The code job's limit in minutes where `ci.code.timeout_minutes` names none.
pub const CODE_TIMEOUT_MINUTES: u64 = 120;
/// What that parameter admits: the upper end is GitHub's own limit.
const CODE_TIMEOUT_RANGE: (u64, u64) = (5, 360);
/// The most sections `governance.spec_records` may name (spec 206 section 3.4).
pub const MAX_SPEC_RECORDS: usize = 8;
/// The longest name `governance.spec_records` admits, in characters.
pub const MAX_SPEC_RECORD: usize = 80;
/// The most ports `ci.code.environment` may declare (spec 159 section 5).
pub const MAX_ENVIRONMENT_PORTS: usize = 16;
/// The most entries `governance.extra_checks` may hold (spec 144 section
/// 3.1); the rendered gate applies the same bound at run time.
pub const MAX_EXTRA_CHECKS: usize = 8;
/// The verbs a `governance.extra_checks` entry may name (spec 144 section
/// 3.1). Each fixes its entry's keys and its argument vector: `reference
/// check` takes `request` and runs `reference check --request <request>`. A
/// verb joins only by a profile revision whose spec shows it reads and
/// never writes.
pub const EXTRA_CHECK_VERBS: [&str; 1] = ["reference check"];
/// What `gate.sh extra` prints when the policy at the base declares none.
pub const NO_EXTRA_CHECKS: &str = "no extra governance check is declared (governance.extra_checks)";
/// The one option an owner signer may carry, and only before a key of a type
/// in [`SECURITY_KEY_TYPES`] (spec 141 section 3.3): the word and one space.
pub const VERIFY_REQUIRED: &str = "verify-required ";
/// The security-key types: the ones whose signature carries a flags byte,
/// and the only ones [`VERIFY_REQUIRED`] is admitted before.
pub const SECURITY_KEY_TYPES: [&str; 2] = [
    "sk-ssh-ed25519@openssh.com",
    "sk-ecdsa-sha2-nistp256@openssh.com",
];
/// The most keys `governance.owner_signers` may pin (spec 119 section 3.1).
pub const MAX_OWNER_SIGNERS: usize = 8;
/// The SSH public key types `governance.owner_signers` admits (spec 119
/// section 3.1); the rendered gate applies the same list at run time.
pub const OWNER_SIGNER_TYPES: [&str; 7] = [
    "ssh-ed25519",
    "sk-ssh-ed25519@openssh.com",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "sk-ecdsa-sha2-nistp256@openssh.com",
    "ssh-rsa",
];
/// The one selection of the runner's machine (spec 110 section 3.1): read
/// once in each step that downloads a pinned tool, after [`PINNED_FETCH`]
/// and before the first download, it sets `arch` or fails the step naming the
/// machine. Rendered at the indentation of a step's `run:` block, without a
/// trailing newline.
pub const RUNNER_ARCH: &str = r#"          # Revision 35 (spec 110): the build for this runner's machine; any other
          # machine fails here, before anything is downloaded.
          case "$(uname -s) $(uname -m)" in
            "Linux x86_64") arch=x86_64 ;;
            "Linux aarch64") arch=aarch64 ;;
            *)
              echo "the pinned tools of profile github-actions-rust have Linux x86_64 and aarch64 builds only; this runner is $(uname -s) $(uname -m)" >&2
              exit 2 ;;
          esac"#;
/// The runner an absent `ci.runner` renders (spec 086 section 3.1).
pub const DEFAULT_RUNNER: &str = "ubuntu-latest";
/// The most labels a `ci.runner` list carries, and the most characters one
/// name or label has (spec 086 section 3.1).
const MAX_RUNNER_LABELS: usize = 8;
const MAX_RUNNER_ENTRY: usize = 64;
/// What `ci.code.free_disk` removes: preinstalled toolchains a Rust build
/// never reads (spec 069 section 3.2). Fixed by the profile.
pub const FREE_DISK_COMMAND: &str = "sudo rm -rf /usr/share/dotnet /usr/local/lib/android /opt/ghc /usr/local/.ghcup /opt/hostedtoolcache/CodeQL || true";
/// The jobs that judge, skipped on a post-merge push (spec 067 section 3.1);
/// code keeps its cache steps.
const POST_MERGE_JOBS: [&str; 7] = [
    "governance",
    "preflight",
    "code",
    "supply-chain",
    "workflow-lint",
    "sg-scan",
    "secret-scan",
];
/// The first line of the supply-chain job's comment in the rendered workflow,
/// where an external code selection's replacement of the code job ends.
const SUPPLY_CHAIN_MARK: &str = "  # Revision 22 (spec 044 section 3.2)";
/// The first line of the workflow-lint job's comment, where the supply-chain
/// job ends and a `ci.supply_chain` selection's replacement of it ends too
/// (spec 140).
const WORKFLOW_LINT_MARK: &str = "  # Revision 22 (spec 044 section 3.4)";
/// The job ids the profile renders, which a declared extra job may not reuse.
const PROFILE_JOB_IDS: [&str; 10] = [
    "governance",
    "preflight",
    "code",
    "supply-chain",
    "workflow-lint",
    "sg-scan",
    "secret-scan",
    "ai-review",
    "review-exception",
    "ci-gate",
];

/// A rendered file's role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// A GitHub Actions workflow.
    Workflow,
    /// A script CI and the local gate run.
    Script,
    /// The policy document the aggregate gate reads at the base.
    Policy,
    /// A `Makefile`, rendered only when none exists.
    Makefile,
    /// A `CODEOWNERS`, rendered only when none exists (S-3).
    Codeowners,
    /// The remote desired-state document (revision 16, spec 012).
    RemoteState,
    /// The managed review guide the AI review reads as governance context
    /// from the base commit (revision 23, spec 056).
    Guide,
}

/// One template of a profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    /// The repository-relative path it renders to.
    pub path: String,
    /// Its role.
    pub role: Role,
    /// The template text, with `{{name}}` parameters.
    pub body: String,
    /// Rendered only when no file of its kind exists.
    pub only_when_absent: bool,
}

/// A profile: a closed value, identified by its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// The id.
    pub id: String,
    /// The revision.
    pub revision: u32,
    /// The templates, in render order.
    pub templates: Vec<Template>,
}

macro_rules! template {
    ($path:expr, $role:expr, $file:expr, $absent:expr) => {
        Template {
            path: $path.to_string(),
            role: $role,
            body: include_str!(concat!("../profiles/github-actions-rust/", $file)).to_string(),
            only_when_absent: $absent,
        }
    };
}

impl Profile {
    /// The one registered profile.
    pub fn registered() -> Profile {
        Profile {
            id: PROFILE_ID.to_string(),
            revision: REVISION,
            templates: vec![
                template!(
                    ".github/workflows/statecraft-ci.yml",
                    Role::Workflow,
                    "workflows/statecraft-ci.yml",
                    false
                ),
                template!(
                    ".github/workflows/statecraft-ai-review.yml",
                    Role::Workflow,
                    "workflows/statecraft-ai-review.yml",
                    false
                ),
                template!(
                    "scripts/statecraft/install-spec-spine.sh",
                    Role::Script,
                    "scripts/install-spec-spine.sh",
                    false
                ),
                template!(
                    "scripts/statecraft/gate.sh",
                    Role::Script,
                    "scripts/gate.sh",
                    false
                ),
                template!(
                    "scripts/statecraft/ci-gate.sh",
                    Role::Script,
                    "scripts/ci-gate.sh",
                    false
                ),
                template!(
                    "scripts/statecraft/ai-review.sh",
                    Role::Script,
                    "scripts/ai-review.sh",
                    false
                ),
                template!(
                    "scripts/statecraft/guard-policy-files.sh",
                    Role::Script,
                    "scripts/guard-policy-files.sh",
                    false
                ),
                template!(
                    "scripts/statecraft/verify-action-pins.sh",
                    Role::Script,
                    "scripts/verify-action-pins.sh",
                    false
                ),
                // Revision 23 (spec 056 section 3.1): the reviewer's contract,
                // rendered identically in every target and read as governance
                // context from the base commit.
                template!(GUIDE_PATH, Role::Guide, "REVIEW.md", false),
                template!("Makefile", Role::Makefile, "Makefile", true),
                template!(".github/CODEOWNERS", Role::Codeowners, "CODEOWNERS", true),
            ],
        }
    }

    /// Look a profile up by id.
    pub fn named(id: &str) -> Option<Profile> {
        (id == PROFILE_ID).then(Profile::registered)
    }

    /// The profile `init plan` and `init apply` render for a repository whose
    /// manifest records `declared` (spec 143 sections 3.1 to 3.3): exactly
    /// the recorded revision, when this binary renders it, which it
    /// establishes by reproducing the recorded identity at every plan. With
    /// no recorded selection, the newest revision. A supplied input, a
    /// declared parameter and a `--spine` request are not arguments here:
    /// none of them changes the revision.
    pub fn declared(declared: Option<&SetupSelection>) -> Result<Profile, Unrenderable> {
        let renderable: Vec<Profile> = RENDERABLE.into_iter().filter_map(Profile::at).collect();
        Profile::declared_among(&renderable, declared)
    }

    /// [`Profile::declared`] over a stated list of renderable profiles: the
    /// rule itself, apart from which revisions this binary carries. The
    /// newest revision named in a refusal is always [`REVISION`].
    pub fn declared_among(
        renderable: &[Profile],
        declared: Option<&SetupSelection>,
    ) -> Result<Profile, Unrenderable> {
        let Some(selection) = declared else {
            return Ok(Profile::registered());
        };
        if selection.revision > REVISION {
            return Err(Unrenderable::Newer {
                declared: selection.revision,
            });
        }
        let Some(profile) = renderable
            .iter()
            .find(|p| p.id == selection.profile && p.revision == selection.revision)
        else {
            return Err(Unrenderable::NotRetained {
                declared: selection.revision,
            });
        };
        // Checked at every plan: a list entry whose identity does not
        // reproduce the recorded one would render different bytes under the
        // same number, and silently change the authority set.
        let computed = profile.identity();
        if computed != selection.identity {
            return Err(Unrenderable::Identity {
                declared: selection.revision,
                recorded: selection.identity.clone(),
                computed,
            });
        }
        Ok(profile.clone())
    }

    /// The profile at `revision`, when [`RENDERABLE`] holds it.
    pub fn at(revision: u32) -> Option<Profile> {
        RENDERABLE
            .contains(&revision)
            .then(Profile::registered)
            .filter(|p| p.revision == revision)
    }

    /// The content identity: a digest over every template, the ignore
    /// fragment and the static policy. A changed byte is a different revision.
    pub fn identity(&self) -> String {
        let mut text = format!("profile {} revision {}\n", self.id, self.revision);
        for t in &self.templates {
            text.push_str(&format!(
                "template {} {:?} {} {}\n",
                t.path,
                t.role,
                t.only_when_absent,
                digest_bytes(t.body.as_bytes())
            ));
        }
        text.push_str(&format!(
            "ignore {}\n",
            digest_bytes(IGNORE_FRAGMENT.as_bytes())
        ));
        text.push_str(&format!(
            "policy {}\n",
            digest_bytes(static_policy().to_string().as_bytes())
        ));
        // Revision 16 (spec 012 section 3.1): the desired-state document's
        // identity is part of the profile's.
        text.push_str(&format!(
            "remote-state {}\n",
            digest_bytes(
                crate::remote_state::static_part(
                    GATE_APP_ID,
                    EXCEPTION_ENVIRONMENT,
                    &credentials()
                )
                .as_bytes()
            )
        ));
        digest_bytes(text.as_bytes())
    }

    /// The source identity its manifest entries carry.
    pub fn source_identity(&self) -> String {
        format!("{SOURCE_PREFIX}{}@{}", self.id, self.revision)
    }
}

/// The reviewer credential names, preferred first; any one satisfies the
/// review's secret requirement.
pub fn credentials() -> Vec<String> {
    vec![PREFERRED_CREDENTIAL.to_string(), CREDENTIAL.to_string()]
}

/// The part of the policy that does not depend on the project.
fn static_policy() -> serde_json::Value {
    serde_json::json!({
        "commands": commands(),
        "jobs": jobs(),
        "review": {
            "tool": REVIEW_TOOL,
            "tool_version": REVIEW_TOOL_VERSION,
            "credential": CREDENTIAL,
            "skip_classes": SKIP_CLASSES,
            "release_candidate_rule": {
                "requires": "a review (findings or no-findings), or an owner exception",
                "exception_environment": EXCEPTION_ENVIRONMENT,
            },
            "findings_rule": {
                "requires": "a no-findings review, or an owner exception approved for the run",
                "exception_environment": EXCEPTION_ENVIRONMENT,
            },
            "never_an_approval": true,
        },
        "authority_rule": authority_rule(),
        "prerequisites": {
            "local": ["an exact spec-spine pin", "rust-toolchain.toml", "Cargo.lock", "a git work tree"],
        },
        "remote": remote_obligations(),
    })
}

/// The command selections at the default parameters: fixed argument
/// vectors, never a guess.
pub fn commands() -> serde_json::Value {
    commands_for(&Parameters::defaults("main".to_string(), Vec::new()))
}

/// The command selections a project's parameters make (revision 4): coverage
/// enforced or reported, an unresolved claim refused or reported (revision 9,
/// spec 010), and the declared authored-content script, if any.
pub fn commands_for(p: &Parameters) -> serde_json::Value {
    let mut coverage = vec![ENGINE, "index", "coverage"];
    if p.enforce_coverage {
        coverage.push("--fail-on-untraced");
    }
    let mut index_check = vec![ENGINE, "index", "check"];
    if p.fail_on_unresolved {
        index_check.push("--fail-on-unresolved");
    }
    let mut governance = vec![
        serde_json::json!([ENGINE, "check", "--fail-on-warn"]),
        serde_json::json!([ENGINE, "lint", "--fail-on-warn"]),
        serde_json::json!(coverage),
        serde_json::json!(index_check),
    ];
    if let Some(script) = &p.authored_content {
        governance.push(serde_json::json!([script]));
    }
    let code = match &p.code {
        Code::Rust => serde_json::json!([
            ["cargo", "build", "--workspace", "--locked"],
            ["cargo", "test", "--workspace", "--locked"],
            [
                "cargo",
                "clippy",
                "--workspace",
                "--all-targets",
                "--locked",
                "--",
                "-D",
                "warnings"
            ],
            ["cargo", "fmt", "--all", "--check"],
        ]),
        Code::External { script, .. } => serde_json::json!([[script]]),
    };
    // Revision 18: the checks preflight orders before the expensive jobs,
    // each of which governance or code also runs.
    let mut preflight = vec![serde_json::json!([ENGINE, "check", "--fail-on-warn"])];
    if matches!(p.code, Code::Rust) {
        preflight.push(serde_json::json!(["cargo", "fmt", "--all", "--check"]));
    }
    serde_json::json!({
        "governance": governance,
        "preflight": preflight,
        "code": code,
    })
}

/// Each CI job, whether it is required, and its rule per event.
pub fn jobs() -> serde_json::Value {
    serde_json::json!({
        "governance": {"required": true, "optional": false, "pull_request": "required", "push": "required", "merge_group": "required"},
        "preflight": {"required": true, "optional": false, "pull_request": "required", "push": "required", "merge_group": "required"},
        "code": {"required": true, "optional": false, "pull_request": "required", "push": "required", "merge_group": "required"},
        // Revision 22 (spec 044 section 3.7): none of the four is optional.
        "supply-chain": {"required": true, "optional": false, "pull_request": "required", "push": "required", "merge_group": "required"},
        "workflow-lint": {"required": true, "optional": false, "pull_request": "required", "push": "required", "merge_group": "required"},
        "sg-scan": {"required": true, "optional": false, "pull_request": "required", "push": "required", "merge_group": "required"},
        "secret-scan": {"required": true, "optional": false, "pull_request": "required", "push": "required", "merge_group": "required"},
        "ai-review": {"required": true, "optional": false, "pull_request": "required-review", "push": "inapplicable", "merge_group": "recorded-review"},
        "review-exception": {"required": true, "optional": false, "pull_request": "owner-exception", "push": "inapplicable", "merge_group": "inapplicable"},
    })
}

/// Revision 5, rule 2: a candidate that changes the authority set needs the
/// owner's exception for its run. The rendered workflow runs the exception
/// job when the base's policy carries this rule, and `ci-gate.sh` enforces it
/// from the base's policy whatever any job reports.
pub fn authority_rule() -> serde_json::Value {
    serde_json::json!({
        "set": [
            "every path in files",
            POLICY_PATH,
            "scripts/statecraft/*",
            "the declared governance.authored_content script",
            "the declared ci.code.script",
            "the declared review.bump_labels tool",
        ],
        "compared": "the candidate's own changes, base...head",
        "requires": "the owner exception approved for the run; in the merge queue, for the run recorded for the entry's pull request",
        "exception_environment": EXCEPTION_ENVIRONMENT,
        "read_at_the_base": ["gate.sh", "install-spec-spine.sh", "ci-gate.sh", "ai-review.sh", "the declared authored-content script", "the declared review.bump_labels tool"],
    })
}

/// What the product states and never performs.
pub fn remote_obligations() -> Vec<String> {
    vec![
        "Settings, Actions: Actions enabled; the workflow token read-only by default".to_string(),
        format!("the secret {PREFERRED_CREDENTIAL} or {CREDENTIAL} visible to the repository, set by the operator ({CREDENTIAL_COMMAND}, or gh secret set {PREFERRED_CREDENTIAL}); the review uses {PREFERRED_CREDENTIAL} when it is set and {CREDENTIAL} otherwise (revision 8), and neither value is ever in a log, a file or a message"),
        format!("branch protection on the default branch: require the status check ci-gate from GitHub Actions (app id {GATE_APP_ID}); branches up to date is not required, because a required merge queue tests each entry on the latest base and, without one, ci-gate judges the pull request's head"),
        "branch protection on the default branch: required approvals 0, and require code-owner review, so ci-gate with the AI review approves ordinary changes and a change to the profile's files needs a review its author cannot give (S-3, R2-2)".to_string(),
        format!("the Environment {EXCEPTION_ENVIRONMENT} with the owner as a required reviewer, for owner exceptions: a release candidate whose review was skipped (S-1), a pull request whose review returned findings (R2-1), a pull request that changes the authority set (revision 5), and a pull request that ratifies a spec (revision 12)"),
        "a merge queue, if the default branch requires one: upgrade to revision 3 first, or merge the upgrade while no queue is required, because ci-gate reads its policy at the base and revision 2 states no merge_group rule; a queue entry is judged by the review recorded for its pull request, never by a second review (revision 3)".to_string(),
        "a new refusal (revision 4): a pull request whose base is not the default branch fails governance, because a stacked pull request merges into another branch and is never judged against the default branch; open each branch off the default branch, or set governance.require_default_base to false".to_string(),
        format!("revision 5: a candidate never judges itself with its own gate. gate.sh, install-spec-spine.sh and the declared authored-content script run as they exist at the base, and a pull request that changes the authority set (the rendered workflows, scripts/statecraft/*, the policy, the declared authored-content script) blocks ci-gate until the owner approves the Environment {EXCEPTION_ENVIRONMENT} for that run. Every re-render of the profile, and every change to a file of the authority set, therefore needs the owner's approval once"),
        "the upgrade from revision 4 to 5 is one pull request judged by the base's revision-4 ci-gate, which reports the authority change and does not block it, so the owner's approval of that pull request is procedural: approve it before merging (revision 5)".to_string(),
        "revision 6: every file under .github/workflows/ is in the authority set, rendered or not, so adding, changing or removing any workflow needs the owner's approval once; a workflow the profile does not render could otherwise report a check named ci-gate".to_string(),
        "revision 7: every rendered script exits in one family contract, 0 ok, 1 finding, 2 refused, 3 usage, 4 failed; a missing spec-spine or a missing declared authored-content script now refuses with 2, a usage error is 3, and a command that broke is 4. A job the project must keep required is declared in ci.extra_required_jobs as a reusable workflow under .github/workflows/ (on: workflow_call); ci-gate needs it and blocks on failed, cancelled and skipped exactly as for its own jobs".to_string(),
        "revision 9: governance.fail_on_unresolved (default true) decides whether gate.sh governance runs index check with --fail-on-unresolved; set it to false only in a corpus that approves specs before it builds them, where an approved spec's unbuilt claim is unresolved by design: index check still runs and reports each such claim, and every other governance check is unchanged (spec 010)".to_string(),
        "revision 10: review.diff_cap defaults to 3000 changed lines; an explicit value from 1 through 20000 remains an operator choice and is preserved on upgrade (spec 017)".to_string(),
        "revision 11: the commit walk copies the spec-spine binary into each commit's temporary worktree as a regular file instead of linking to a binary outside it, so spec-spine's containment rule (its spec 144, from 0.28.0) can read every commit's tree; the walk's verdicts are otherwise unchanged (spec 023)".to_string(),
        "revision 12: the AI review leaves a managed file out only when its bytes match the digest the policy records, sends a file that only removes lines as a list under review.deletion_cap, measures the change in estimated tokens (bytes / 3) against a call budget of half review.context_tokens and a ceiling of review.max_calls calls, and reviews a larger change in file groups whose verdicts are merged; review.diff_cap is an added-line backstop, 20000 unless declared. With governance.require_ratified (default true) the coupling steps refuse a changed path a draft spec owns, and a pull request that moves a spec to approved needs the owner exception (spec 024)".to_string(),
        "revision 13: the repository-local spec-spine is installed at .bin/spec-spine. The installer builds in a scratch root outside the repository and atomically moves only the executable into .bin; rendered gates, workflow caches, commit checks, policy commands, delivered hooks and local resolution use that one location. The previous .tooling ignore remains on upgrade, and .bin is also ignored (spec 031)".to_string(),
        "revision 14: external code selection runs the project-owned reusable workflow and script behind the required code job; that script joins the trusted-base authority set, and failed, cancelled or skipped code still blocks ci-gate (spec 032)".to_string(),
        "revision 15: an exact consented spec-spine pin move is reviewed with its initialization plan, and the managed installer reads that adopted pin; this changes no required remote check or branch-protection authority (spec 033)".to_string(),
        format!("revision 16: the profile renders {} (schema {}), a canonical desired-state document of what this profile expects of the remote: required checks with their App, the extra required jobs and their aggregation by ci-gate, code-owner review and the governed paths CODEOWNERS covers, the merge queue (remote.merge_queue), the exception Environment and its reviewers (remote.exception_reviewers), workflow-token defaults, secret names, and repository custom properties (remote.custom_properties). An omitted field is no claim. `doctor --remote` compares every field read-only and reports each as matching, drifted, unavailable, unauthorized, unsupported or unverified; this product never applies it, and an owner-operated applier outside this product needs its own authorization (spec 012)", crate::remote_state::PATH, crate::remote_state::SCHEMA),
        format!("revision 17: the AI review reads governance documents as Git blobs at the base commit (AGENTS.md, .statecraft/AGENTS.md, standards/spec/constitution.md, standards/spec/contract.md by default, absent ones recorded as absent) plus review.context_paths, at most {MAX_CONTEXT_PATHS} literal repository-relative paths read from the policy at the base, never from the candidate; the documents must fit a quarter of review.context_tokens whole or the review refuses with 2 before any provider call, every call's whole input must fit three quarters of it, the diff budget is what remains (at most half), and the evidence records each document's blob, digest and length and each call's budget (spec 041)"),
        "revision 18: a newer push to a pull request cancels the work of that pull request's older statecraft-ci run, job by job: every job but review-exception and ci-gate has a concurrency group of its pull request and job, because a run waiting on the owner exception is never cancelled by a group and would hold a workflow-level one (spec 059), while a push to the default branch and each merge-queue entry keep groups of their own run; a preflight job (the pull request's base, the committed artifacts' freshness, and cargo fmt for a Rust code selection) runs before code and every declared extra job, which need it, so a stacked pull request skips them unless it carries the label statecraft:stacked-ci; every preflight check also runs in governance or code, and a base gate.sh without the verb judges nothing; the code job restores the cargo cache on every event and saves it only on a push to the default branch, with incremental compilation off and line-table debuginfo (specs 058 and 059)".to_string(),
        "revision 19: a blocked ci-gate reports failed jobs of its own run attempt, their first failed step and at most five error lines each in the step summary and as at most ten annotations; this is best effort, never changes the verdict or exit code, and fences or escapes candidate text; before saving the code job cache, the job drops workspace artifacts on the same default-branch condition (spec 060)".to_string(),
        "revision 20: reviewer calls stream partial events; 180 seconds of silence stops a call and retries it once with fresh cwd and home, a second stall skips as transient, and the review job allows 20 minutes (spec 061)".to_string(),
        "revision 21: every review or visible skip publishes a statecraft-ai-review check run after its evidence artifact, with the exact record and a success, failure or neutral conclusion; fork heads are excluded and publication failures fail the job (spec 062; 044 moves to 22)".to_string(),
        "revision 22: four more required jobs, each a need of ci-gate and none optional: supply-chain (cargo deny against the committed deny.toml, cargo audit when .cargo/audit.toml exists, cargo vet --locked when supply-chain/config.toml exists, each tool a digest-verified release at an exact version, with the candidate's .cargo/config.toml removed first), workflow-lint (zizmor offline over .github/workflows, then verify-action-pins.sh: every action by 40-hex commit digest with a `# <ref>` comment, a docker image by sha256, or a local path), sg-scan (ast-grep scan when sgconfig.yml exists) and secret-scan (gitleaks, digest-verified, over the change's commits, reporting rule and location and never the value). On a pull request governance runs guard-policy-files.sh: a change to deny.toml, .cargo/audit.toml, supply-chain/, any Cargo.toml or Cargo.lock, spec-spine.toml or docs/adoption/spec-spine.md beside any other path, apart from the generated .statecraft/derived/ and .statecraft/environment.json, fails and must be split, so an upgrade that also moves the spec-spine pin is two pull requests. A target needs a committed deny.toml to select this revision; the plan withholds the profile without one (spec 044)".to_string(),
        format!("revision 23: the profile renders {GUIDE_PATH}, the reviewer's contract, as a managed file verified by digest and identical in every target, and the AI review's default governance context becomes {} in that order: the managed guide and the repository's own REVIEW.md are read as blobs at the base commit, an absent REVIEW.md is recorded as absent, a candidate's edit to either is review data read as context only once it is on the base, and both count whole against the context's quarter of review.context_tokens, so a guide that does not fit refuses with 2 before any provider call (spec 056); a review, and only a review, also writes the advisory statecraft/ai-prescreen/v1 claim about the head into its evidence record and beside it as ai-prescreen.json, naming the model, the prompt and governance-context digests read at the base, the verdict word and the findings count, never an approval (spec 054)", DEFAULT_CONTEXT_PATHS.join(", ")),
        format!("revision 24: where remote.merge_queue.required is true, a push to the default branch is a post-merge push, because the queue already judged that exact commit and GitHub fast-forwards the branch to it: governance, preflight, supply-chain, workflow-lint, sg-scan and secret-scan are skipped, code runs only its cache steps (the spec-spine cache, a lookup of the cargo key, and on a miss the build that fills it and the save), and ci-gate admits them by the policy's post-merge rule only when the pushed commit passed ci-gate in a completed merge-queue run of statecraft-ci, so a push that bypassed the queue blocks and ci-gate still reports a check run on the pushed commit. A declared extra job's workflow, and an external code selection's, must declare the boolean workflow_call input {POST_MERGE_INPUT}, which the profile passes as true on such a push so it can skip its expensive steps; the plan refuses a workflow that does not declare it. The push of the upgrade's own merge commit is judged by the base's revision-23 rules and blocks once; without a required queue, push behaviour is unchanged (spec 067)"),
        format!("revision 25: the setup parameter ci.code.free_disk, a boolean and false by default, renders one step in the managed code job before the build that prints df -h /, runs `{FREE_DISK_COMMAND}` and prints df -h / again, never failing the job; on a post-merge push it runs only when the cargo key missed; beside an external ci.code it refuses the plan, and off, the workflow is revision 24's (spec 069)"),
        "revision 26: every finding of the AI review carries a severity (low, medium or high) and a category (correctness, security, authority, ratification or other), a missing or unknown one read as high, and an id, the first twelve hex digits of the sha256 of its path, line and summary; a pull request whose findings are all low and other, each answered by a `Review note (<sha8>): <id>` line of its body for that head, last edited by its author or by someone with write access, needs no owner exception, in the pull request and in the merge queue; statecraft-ci also runs on an edited pull request, and keeps the review recorded for that head, base and pull request rather than reviewing again (spec 068)".to_string(),
        "revision 27: the policy-isolation guard gives a Cargo.toml or Cargo.lock a fourth class, version-only, when both revisions hold it and it is unchanged once every workspace package's version is masked (Cargo.toml's [package] or [workspace.package] version and the version of an inline table that also names a path; Cargo.lock's version of a [[package]] without a source); like generated paths it is ignored, so a release bump beside its changelog and re-blessed fixtures is one pull request, while any dependency, source or lockfile-format change keeps the file policy (spec 071)".to_string(),
        "revision 28: the policy-isolation guard ignores spec-spine.toml as version-only when both revisions hold it, its only change is required_version, and the head pins the version its root Cargo.toml declares for the workspace (a repository that pins itself), and ignores a spec.md whose front matter names, quoted, a policy path the change also changes (the owning spec the coupling gate requires beside it); a consumer's pin move and every other path keep their class. The obligations no longer ask for branches up to date, and the gate's comments no longer assume merge commits (spec 072)".to_string(),
        "revision 29: the policy-isolation guard ignores, as new-crate, a Cargo.toml in a directory the merge base holds nothing in whose every table is one a crate needs (no workspace, patch, replace or profile table, no links key) and whose every dependency is a single line inheriting from the workspace or a path to a workspace crate, and a Cargo.lock whose header and every block with a source are unchanged after revision 27's mask, whose existing sourceless blocks differ at most in their dependency lists, and whose added blocks are sourceless and named by such a manifest; a new crate that adds no package lands in one pull request, and any registry or git package change keeps the file policy (spec 073)".to_string(),
        "revision 30: every pinned tool download of the supply-chain, workflow-lint, sg-scan and secret-scan jobs goes through one rendered function that makes at most five attempts, pausing 5, 10, 20 and 40 seconds, retries a transport failure and an HTTP 408, 429, 5xx or 6xx answer, fails at once on any other answer such as 403 or 404, and verifies the pinned SHA-256 once after the attempt that succeeded, never retrying a mismatch; the tools, versions, digests and URLs are unchanged, and this changes no required remote check or branch-protection authority (spec 076)".to_string(),
        "revision 31: the policy-isolation guard's generated class is every path under the derived directory, and .statecraft/environment.json; the derived directory is the derived_dir of the [layout] table of spec-spine.toml at the merge base, never at the head, so a change cannot declare its own paths generated, and .derived, spec-spine's default, when the merge base holds no spec-spine.toml, no [layout] table or no such line; a value that is empty, absolute, has a .. segment or a character outside ASCII letters, digits, '.', '_', '-' and '/' makes the guard exit 2 naming it; a target that declares .statecraft/derived gets revision 30's answer for every change, and this changes no required remote check or branch-protection authority (spec 077)".to_string(),
        "revision 32: the policy-isolation guard ignores, as territory, a path inside a unit of a ratified move: a spec.md that at the merge base, and never at the head, has status approved, has an implementation other than complete and names, quoted, in its front matter a policy path the change changes; the units are the directory and file paths of that front matter's extends and establishes entries, compared as a literal prefix or a literal equality, and a unit path that is empty, absolute, has a .. segment or is . admits nothing; a policy path is never territory and a path outside the units stays other; the report names each ratified move and the paths it admitted; with no ratified move the guard's answer for every change is revision 31's, and this changes no required remote check or branch-protection authority (spec 079)".to_string(),
        format!("revision 33: the setup parameter ci.runner, one runner name or a list of one to {MAX_RUNNER_LABELS} runner labels, each 1 to {MAX_RUNNER_ENTRY} characters of ASCII letters, digits, '.', '_' and '-', is rendered into every runs-on of the two managed workflows, the same value in every job, a list in flow form; absent, it is {DEFAULT_RUNNER} and both workflows are revision 32's; a recorded value is kept on upgrade, any other runner adds an obligation that names it, and a managed workflow that differs from what its recorded revision rendered only in runs-on values and comment lines, with one value in every job of both workflows, is upgraded with that value recorded as ci.runner instead of being reported as customized; a project-owned workflow names its own runner, and this changes no required remote check or branch-protection authority (spec 086)"),
        "revision 34: the AI review lists in SUBJECT, after the changed paths, the changed paths under each review.exclude prefix, which it is not shown: the prefix, the exact count and the names, sorted, up to 50 in all, with a line saying how many more there are, read from git's name list for the same range and counted in the fixed input; the prompt states that each is part of the change, present at the head and verified by other required checks, and is never reported as missing, uncommitted, stale or unreviewed; a finding still cites only a path the diff shows, and with no excluded path changed the input is revision 33's; an absent review.exclude is the derived_dir of the [layout] table of the target's spec-spine.toml as the plan reads it, and .derived, spec-spine's default, with no file, no [layout] table or no such line, so a target that declares .statecraft/derived renders revision 33's workflow; a recorded review.exclude is kept on upgrade, and this changes no required remote check or branch-protection authority (spec 088)".to_string(),
        "revision 35: each step of the managed workflow that downloads a pinned tool reads the runner's machine once with uname, before any download, and installs the build for Linux x86_64 or Linux aarch64, each with its own URL and pinned SHA-256 verified by revision 30's function; the x86_64 builds are revision 34's, and on aarch64 cargo-vet 0.10.3, which publishes no such build, is built with cargo install --locked from its crates.io source package, pinned by SHA-256, only when supply-chain/config.toml is present; any other machine fails the step with exit 2, naming it, before anything is downloaded; the tool versions are unchanged, and this changes no required remote check or branch-protection authority (spec 110)".to_string(),
        "revision 36: no pipe in a rendered script has a reader that stops before its writer is done: an early-answering reader in the policy-isolation guard reads the rest of its input, a membership test reads no pipe, the AI review's greps read here-strings, the CI gate's failure summary reads its log to the end, and the action-pin check reads its file list from a here-document; so no writer meets a closed pipe and no write error reaches standard error, whatever the caller's SIGPIPE disposition; the guard's output and exit are revision 35's for every change, and this changes no required remote check or branch-protection authority (spec 113)".to_string(),
        format!("revision 37: where ci-gate requires the owner exception (an authority change, a ratification, a review with findings not all answered, a release candidate whose review was skipped) and finds it approved, it also requires an SSH signature, made with ssh-keygen -Y sign under the namespace statecraft-reserved-act, over the four-line statement naming the repository, the pull request and its head commit, verifying against a key the policy at the base pins; the signature is read from the pull request's comments, whose author is never read, and a new head needs a new signature; in the merge queue an entry whose recorded exception was approved is verified again over its pull request's head; the setup parameter governance.owner_signers pins one to {MAX_OWNER_SIGNERS} SSH public keys, each a key type and its base64 with no options and no comment, and a base whose policy pins none admits no such pull request, so the plan that adopts this revision declares it; the environment approval is still required, and this changes no required remote check or branch-protection authority (spec 119)"),
        "revision 38: ci-gate reads from the base and the candidate each changed spec.md whose frontmatter implementation is complete at the head and anything else, or absent, at the base, and reads the completion policy, the member project.review.completion of .statecraft/environment.json, at the base only; where that policy is owner, which an absent declaration or member and any value other than delivery also mean, such a move to complete requires the owner exception on a pull request and in the merge queue exactly as a ratification does, whatever the AI review reported, and so the owner's signature (revision 37), and one exception and one signature cover a pull request that is also a ratification; under owner the pull request that sets the policy to delivery requires it too; where the policy at the base is delivery the move is reported and the gate asks nothing for it (spec 085); the governance job reports the same reading as its completion output, which only decides whether the review-exception job runs, and this changes no required remote check or branch-protection authority (spec 133)".to_string(),
        "revision 39: where the completion policy at the base is delivery, a move of a spec to complete requires the owner exception and the owner's signature as under owner, on a pull request and in the merge queue, unless the candidate has the shape of the completion commit land open makes (spec 085 section 3.4): its head has one parent, which is not the fork point; the head changes one specs/<id>/spec.md, in the one implementation line of its front matter, and otherwise only paths under the derived directory spec-spine.toml declares at the fork point; its message is statecraft: <id> implementation complete; the spec is approved and pending or in-progress at the fork point; the commits under the head change no spec's status or implementation; and the pull request's body carries a Statecraft-Completion: delivery line naming the head; a queue entry is one squashed commit, so there the gate requires the pull request's own ci-gate to have passed at its head with the exception skipped, the group's two trees to show that one move and no other lifecycle change, and the pull request's head commit, read through the API, to have that shape, and anything it cannot establish requires the recorded owner exception; the gate proves a shape and not who made the commit, so a hand-made commit of that shape passes, and this changes no required remote check or branch-protection authority (spec 134)".to_string(),
        format!("revision {SUPPLY_CHAIN_SELECTION_SINCE}: the setup parameter ci.supply_chain selects what the required supply-chain job runs, and nothing about the target's files chooses it: {{\"kind\":\"cargo\"}}, the default, keeps revision 39's job (cargo deny, cargo audit, cargo vet) and its deny.toml prerequisite; {{\"kind\":\"external\",\"workflow\":<path>}} renders the job as a call of the project's own reusable workflow directly under .github/workflows/ (on: workflow_call), with contents: read and no inherited secret, and that workflow is a prerequisite; {{\"kind\":\"none\"}} renders a job that installs nothing, says `{SUPPLY_CHAIN_OFF}` and passes, and ci-gate states in its summary on every event that no dependency check judged the change whenever the policy at the base says none; under external and none deny.toml is not a prerequisite; the selection is recorded in the policy as parameters.supplyChain and jobs.supply-chain.mode, so changing it is an authority change that needs the owner exception; supply-chain stays a required need of ci-gate under every kind, and this changes no required remote check or branch-protection authority (spec 140)"),
        format!("revision {OWNER_SIGNERS_REQUIRED_SINCE}: governance.owner_signers is a prerequisite, so a project that pins no owner signer is withheld until it pins one; an entry is a bare key or exactly `verify-required`, one space and a security key; ci-gate itself reads the flags of a security-key signature ssh-keygen verified, because OpenSSH checks neither, and admits it only with user presence (0x01) and, for a key marked verify-required, user verification (0x04); doctor --remote reports reviewException.ownerAct, drifted when no signer is pinned and the exception Environment asks no reviewer or lets the author approve; no required check and no branch-protection expectation changes (spec 141)"),
        format!("revision {REVIEW_BASE_TEXT_SINCE}: the managed review guide {GUIDE_PATH} gains two rules in the reviewer's contract: the base text of a file a change rewrites is what the change replaces and is never by itself evidence against it; and a claim about state outside the repository (a registry, a release, a hosted service, another repository) is reported at medium or high only when supplied evidence beyond the diff contradicts it, and otherwise at most as a low finding in the category other, worded as a question; the guide is the only template whose text changes, and the review's context, budget, severities and the gate are unchanged (spec 142)"),
        format!("revision {EXTRA_CHECKS_SINCE}: the setup parameter governance.extra_checks names up to {MAX_EXTRA_CHECKS} read-only spec-spine checks the governance job runs after its own, as `gate.sh extra`; each entry is one verb from a closed list with its arguments in a closed form (today {{\"verb\":\"reference check\",\"request\":<path>}}, run as `spec-spine reference check --request <path>`), never a shell word, a flag or a path outside the repository; the entries are read from the policy at the base, so changing them is an authority change, every entry runs under the family exit contract and the step fails with the worst result; with none declared the step says so and passes; no required check and no branch-protection expectation changes (spec 144)"),
        format!("revision {REVIEW_DERIVED_EXCLUSIONS_SINCE}: the AI review adds to the prefixes review.exclude names, after them and without repeats, the derived_dir of the [layout] table of spec-spine.toml and the outputDir of the export request named by each reference check entry of governance.extra_checks, all read at the base and never the candidate; a value is added only when it is a plain repository-relative path that lies inside and contains none of specs/, standards/, .github/, .claude/, scripts/, the .statecraft/ area outside the derived directory, AGENTS.md, REVIEW.md, spec-spine.toml, the policy file, a governance-context document or the request, and SUBJECT names each one not added and why; SUBJECT lists the changed paths under each derived prefix with its source; ai-review.sh is the only template whose text changes, and review.exclude, its default and the gate are unchanged (spec 145)"),
        format!("revision {DRAFT_EXTENDS_SINCE}: with governance.require_ratified, the coupling steps still refuse a changed path a draft spec owns by establishes, and refuse a path a draft owns only by extends only when the same change also changes that draft's spec.md; otherwise every other coupling rule applies to the path unchanged; each owner record's edge is read from index owner --json, from a typed edge member when spec-spine provides one and from the claim's trailing (establishes) or (extends) otherwise, and a record whose edge cannot be read is treated as establishes; gate.sh is the only template whose text changes, and no required check and no branch-protection expectation changes (spec 158)"),
        format!("revision {RUNNER_ENVIRONMENT_SINCE}: the setup parameter ci.code.environment, absent by default, lists 1 to {MAX_ENVIRONMENT_PORTS} distinct TCP ports (1 to 65535) the repository's tests refuse a listener on; when declared, the managed code job runs the step `Check the runner environment` on Linux after checkout and before the spec-spine install, the cache restore and the build: it reads /proc/net/tcp and /proc/net/tcp6, and a socket in state LISTEN on a declared port, whoever owns it, an unreadable table or a malformed line fails the job with one `::error title=environment failure::` annotation naming the table, the port and the owning UID, saying the runner, not the change, failed, and giving the rerun of the failed job as the remedy; a last step that runs only when the job failed after that step passed reads the tables again and writes the same annotation for a listener that started during the job, never changing the job's result; no test, boundary rule or check verdict changes; beside an external ci.code it refuses the plan, and absent, the workflow is revision 45's; no required check and no branch-protection expectation changes (spec 159)"),
        format!("revision {REVIEW_COMPLETION_SINCE}: ci-gate and the governance job read the completion policy project.review.completion at the base as review exactly when it is the string review, delivery as delivery, and everything else, the reserved word platform included, as owner, never from the candidate; under review a move of a spec to complete needs nothing more on a pull request whose ai-review job of this run ended success with the result no-findings, and otherwise (findings, answered or not, a skipped class, no result) needs the owner exception and the owner's signature as under owner; in the merge queue it needs nothing more only when the review recorded for the entry's pull request at its head is no-findings and that run's ci-gate ended success, and otherwise the recorded exception, verified again; a candidate whose head declares a policy neither owner nor the base's needs the owner exception whatever the base's policy, and one that sets review prints what an adopter gives up (spec 166 section 3.9); authority changes, ratifications, findings and skipped release-candidate reviews are unchanged; the governance job's completion output is true, review or false, and the review-exception job also runs for review with a result other than no-findings; ci-gate.sh and statecraft-ci.yml are the only templates whose text changes, and no required check and no branch-protection expectation changes (spec 166)"),
        format!("revision {UNREAD_REVIEW_SINCE}: on every pull request a review result of skipped:oversized or skipped:transient requires the owner exception approved for the run and the owner signature, with a block naming the class and for transient a re-run of the review job as the first remedy; in the merge queue either recorded class requires the recorded owner exception to have ended success, verified again; skipped:draft, skipped:fork and skipped:dependabot and the release-candidate rule for every skip are unchanged; ci-gate.sh is the only template whose text changes, and no required check and no branch-protection expectation changes (spec 173)"),
        format!("revision {BASE_TOOLS_SINCE}: a job that gives a verdict takes its tools and their configuration from the base or from a verified release, treats the candidate's tree as data, and gives every verdict before anything of the candidate's runs: the pinned spec-spine is a release binary whose build attestation names a commit on that repository's main, installed in each job, never restored from a cache and never a tracked file, and a pin below the base's is refused; the Rust toolchain is the released one the candidate names, with no path, and the format check reads no candidate alias; the secret scan, the workflow lint and the review read their configuration and Git attributes from the base; the changed paths are listed without rename detection or quoting, and a spec whose front matter is not in the plain form, or that reads otherwise to spec-spine, is refused by governance and counts as a ratification; a derived directory declared in another form is refused; a waiver in the pull request's body needs the owner exception, on a pull request and in the merge queue, unless every path it covers is a dependency manifest or a lock file; ci-gate reads a run's own status and not GitHub's status filter when it looks for the recorded run; the reviewer is installed for its run alone; a spent account limit or any other 429 blocks the review and is never a skip; actions/checkout is 7.0.1 and actions/upload-artifact 7.0.2; ai-review.sh, ci-gate.sh, gate.sh, install-spec-spine.sh, statecraft-ai-review.yml and statecraft-ci.yml are the only templates whose text changes, and no required check and no branch-protection expectation changes"),
        format!("revision {OWNER_ACT_V2_SINCE}: wherever ci-gate requires the owner's signature (specs 119, 133, 134 and 141), it admits a version 1 signature for the head as before, or a version 2 signature over the five-line statement `statecraft reserved act v2`, `repository: <owner>/<name>`, `pull-request: <number>`, `base: <base branch name>`, `content: sha256:<digest>` that the gate builds itself, the digest being SHA-256 over the -U0 diff from the merge base of the head and the base, without spec 145's derived prefixes read at the base, with index lines dropped, hunk headers reduced to @@, file sections sorted bytewise and no whitespace normalised; the signature is read from a statecraft-owner-act check run's output on the head or from a comment, newest first and at most one hundred, verified against governance.owner_signers as spec 141 verifies, flags byte included, and the record's own statement, digest, conclusion, title and source are never read; in the merge queue the statement names the queued pull request and its base branch and the digest is the group's change; the gate job of statecraft-ci.yml gains checks: read; every diff the scripts and the workflow take of a change reads its submodule entries whatever .gitmodules says of them; ci-gate.sh, gate.sh, ai-review.sh, guard-policy-files.sh and statecraft-ci.yml are the only templates whose text changes; the optional governance.approval_app adds the second required check statecraft-owner-act from that App id, and a project that declares none keeps exactly one required check (spec 169)"),
        format!("revision {BUMP_LABELS_SINCE}: the setup parameter review.bump_labels, absent by default, is the path of one comparison tool the project keeps, a tracked Python 3 script; where the base's policy names it and a pull request changes the workspace version, a step of the review job that holds no credential runs it as the base has it, for at most five minutes, behind a git that passes on rev-parse, ls-tree and cat-file --batch alone; the review checks its file, of the form rustev/bump-labels/v1, against its own listing of the change and leaves out exactly the files labelled mechanical, all or none, each a regular, non-executable file at both commits and no protected path; SUBJECT names them, and the evidence record says what the comparison found or why it left nothing out; the tool's path joins the authority set, and without the parameter the review is revision 50's (spec 196)"),
        format!("revision {BUMP_VERDICT_SINCE}: where review.bump_labels is set and a pull request changes the workspace version, the review's comment, the notice of a review skipped after the comparison and the summary of the statecraft-ai-review check each carry one line that names the two versions, the tool and its blob, the counts of labels and of notes, or why no file was left out; each value in it stands in a code span it cannot close; the evidence record keeps the tool's notes, each as one string of compact ASCII JSON, whole ones up to 4,000 characters, with their exact number; what is left out and what the reviewer is shown are unchanged; without the parameter, and where the version does not change, the comment, the notice and the summary are revision 51's; ai-review.sh is the only template whose text changes, and no required check and no branch-protection expectation changes (spec 205)"),
        format!("revision {APPROVED_TEXT_SINCE}: ci-gate reads each changed spec.md whose status at the base is approved, at the base and at the head, and requires the owner exception and the owner's signature, as for a ratification, when anything differs outside the front matter keys extends, establishes, depends_on and implementation, the front matter's comments and blank lines, the record sections and Verification, when the file is gone or does not read plainly, and when a command inside a verify block of Verification does not stand at the head in its order in a block of the same label; the gate names each file and what changed; no act taken in the cell admits it; the setup parameter governance.spec_records lists 1 to {MAX_SPEC_RECORDS} record sections, is read from the policy at the base, and unset is the one section Resolved decisions, so a project whose record section has another name sets it when it upgrades, or its builds ask for a signature each time (spec 206)"),
        format!("revision {VERIFIED_ENGINE_SINCE}: on a runner, every spec-spine that gives a verdict is the released archive of the exact pinned version, accepted only with the build provenance revision {BASE_TOOLS_SINCE} asks for, and is installed anew in each job; cargo no longer builds it there; the download is attempted at most five times, with pauses of 5, 10, 20 and 40 seconds, and a release or an archive that does not exist, or a verification that fails, is not retried; without a verified archive the job fails and one line names the version and the reason; with governance.gate_each_commit, the engine of a commit that pins another version is installed by the same rule, by the installer read at the base, and every one of them before the first commit is judged; a success names the version and the commit it was built from; so a self-hosted runner that runs these jobs must be Linux x86_64 or aarch64 with gh on PATH, and a workflow of the project's own that runs install-spec-spine.sh on a runner must give it GH_TOKEN; on a person's machine cargo installs it as before; gate.sh and install-spec-spine.sh are the only templates whose text changes, and no required check and no branch-protection expectation changes (spec 207)"),
        format!("revision {OWNER_ACTS_SINCE}: the AI review is told which changes need the owner exception whatever it reports, and that the absence of such an act is no finding; the list is worked out from Git alone by the ci-gate.sh at the base (`ci-gate.sh owner-acts <base> <head>`), each line a kind (authority, ratification, approved-text, completion, completion-policy) and a path; a path with a character outside letters, digits, `.`, `_`, `-` and `/`, and every line after the hundredth, is left off and counted; the evidence record holds the list, and where it could not be worked out, as on the pull request that brings this revision, the comment and the record say so and the review is what it was; a move to complete under the policy review, one that lacks only its line in the body, and a waiver are never on it; every other defect, a claim of the owner's act in the candidate, and an act that seems needed and is not on the list are reported as before; the gate never reads the list and asks for what it asked before; a REVIEW.md of the repository's own that calls a missing act a finding yields to the list, and may say so; ci-gate.sh, ai-review.sh and the managed review guide are the only templates whose text changes, and no parameter, no required check and no branch-protection expectation changes (spec 215)"),
        format!("revision {JOB_LIMITS_SINCE}: the managed code job ends after {CODE_TIMEOUT_MINUTES} minutes, or after the whole number of minutes from {} to {} that the setup parameter ci.code.timeout_minutes names, and every other job of statecraft-ci that runs steps after 20; the time that review-exception waits for its approval does not count; a job that its limit ended is a failure at ci-gate, and a runner that holds it is released by GitHub then and not after six hours; a job that calls a workflow of the project's own (ci.code or ci.supply_chain external, ci.extra_required_jobs) takes no limit from here, so the project sets timeout-minutes in that workflow; the parameter beside an external ci.code refuses the plan; the CI workflow is the only template whose text changes, and no required check and no branch-protection expectation changes (spec 220)", CODE_TIMEOUT_RANGE.0, CODE_TIMEOUT_RANGE.1),
        "a repository that already runs these checks by hand keeps them by setting governance.enforce_coverage (index coverage --fail-on-untraced), governance.authored_content (the script's path; absent or not executable refuses), governance.authored_content_text (the title, the body and every commit message), governance.gate_each_commit (each commit's tree passes the gate and cargo fmt) and governance.require_signed_commits (each commit verified as signed by GitHub) (revision 4)".to_string(),
    ]
}

/// The parameters a project may set, validated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Parameters {
    /// Approval App required-check source (spec 169 section 3.5).
    #[serde(rename = "approvalApp", skip_serializing_if = "Option::is_none")]
    pub approval_app: Option<ApprovalApp>,
    /// The owner credentials pinned for acts recorded in a cell (spec 172
    /// section 3.3), in the policy's form.
    #[serde(rename = "cellActs", skip_serializing_if = "Option::is_none")]
    pub cell_acts: Option<CellActs>,
    /// `review.bump_labels`: the comparison tool that says which files of a
    /// version bump the AI review may leave out (revision 51, spec 196).
    /// Absent from the policy when none is declared.
    #[serde(rename = "bumpLabels", skip_serializing_if = "Option::is_none")]
    pub bump_labels: Option<String>,
    /// Project-owned code selection, required locally and in CI (spec 032).
    pub code: Code,
    /// `ci.supply_chain`: what the required supply-chain job runs (revision
    /// 40, spec 140). Named in camelCase in JSON, as spec 006's convention
    /// asks of a new key; the rendered gate reads it at the base.
    #[serde(rename = "supplyChain")]
    pub supply_chain: SupplyChain,
    /// `governance.extra_checks`: the read-only spec-spine checks the
    /// governance job runs after its own (revision 43, spec 144), in the
    /// order declared. Absent from the policy when none is declared; the
    /// rendered gate reads it at the base.
    #[serde(rename = "extraChecks", skip_serializing_if = "Vec::is_empty")]
    pub extra_checks: Vec<ExtraCheck>,
    /// The branch a push is gated on.
    pub default_branch: String,
    /// The added-line backstop (revision 12, spec 024; changed lines before).
    pub diff_cap: u64,
    /// `review.context_tokens`: the reviewer's context window, in estimated
    /// tokens; one call carries at most half of it as diff (revision 12).
    pub context_tokens: u64,
    /// `review.max_calls`: the most reviewer calls one pull request may take
    /// (revision 12).
    pub max_calls: u64,
    /// `review.deletion_cap`: the estimated tokens the deletion list may take
    /// before it is truncated (revision 12).
    pub deletion_cap: u64,
    /// Repository-relative prefixes excluded from the review diff.
    pub exclude: Vec<String>,
    /// `review.context_paths`: governance documents the review reads from
    /// the base commit beside the defaults (revision 17, spec 041). Named in
    /// camelCase in JSON, as spec 006's convention asks of a new key; the
    /// keys before it are grandfathered with the manifest.
    #[serde(rename = "contextPaths")]
    pub context_paths: Vec<String>,
    /// The glob over head refs that makes a pull request a release candidate.
    pub release_branch_pattern: String,
    /// The owners a rendered CODEOWNERS names (empty: none is rendered).
    pub code_owners: Vec<String>,
    /// `governance.enforce_coverage`: coverage refuses an untraced file
    /// rather than reporting it (revision 4, rule 1).
    pub enforce_coverage: bool,
    /// `governance.authored_content`: the authored-content script, required
    /// when declared; unset, no authored-content step runs (rule 2).
    pub authored_content: Option<String>,
    /// `governance.authored_content_text`: the declared script also judges
    /// the pull request's title and body and every commit message (rule 3).
    pub authored_content_text: bool,
    /// `governance.gate_each_commit`: each commit's tree passes the gate and
    /// the format check (rule 4).
    pub gate_each_commit: bool,
    /// `governance.require_signed_commits`: each commit is verified as signed
    /// by GitHub (rule 4).
    pub require_signed_commits: bool,
    /// `governance.require_default_base`: a pull request whose base is not
    /// the default branch fails governance (rule 5).
    pub require_default_base: bool,
    /// `governance.fail_on_unresolved`: `index check` refuses an unresolved
    /// claim rather than reporting it (revision 9, spec 010).
    pub fail_on_unresolved: bool,
    /// `governance.require_ratified`: the coupling steps refuse a changed
    /// path a `draft` spec owns (revision 12, spec 024).
    pub require_ratified: bool,
    /// `governance.owner_signers`: the SSH public keys whose signature admits
    /// an approved owner exception (revision 37, spec 119), each a key type
    /// and its base64. Empty when the project pins none, and then absent
    /// from the policy. Named in camelCase in JSON, as spec 006's convention
    /// asks of a new key.
    #[serde(rename = "ownerSigners", skip_serializing_if = "Vec::is_empty")]
    pub owner_signers: Vec<String>,
    /// `governance.spec_records`: the sections of an approved spec that record
    /// what a build chose, whose text ci-gate leaves free (revision 53, spec
    /// 206). Empty when the project names none: then the one section
    /// `Resolved decisions` is free, and the policy has no such member.
    #[serde(rename = "specRecords", skip_serializing_if = "Vec::is_empty")]
    pub spec_records: Vec<String>,
    /// `ci.code.free_disk`: the managed code job frees runner disk before it
    /// builds (revision 25, spec 069). Named in camelCase in JSON, as spec
    /// 006's convention asks of a new key.
    #[serde(rename = "freeDisk")]
    pub free_disk: bool,
    /// `ci.code.environment`: the TCP ports a runner listener on which fails
    /// the managed code job before it builds (revision 46, spec 159), in the
    /// order declared. Absent from the policy when none is declared. Named
    /// in camelCase in JSON, as spec 006's convention asks of a new key.
    #[serde(rename = "codeEnvironment", skip_serializing_if = "Vec::is_empty")]
    pub code_environment: Vec<u16>,
    /// `ci.code.timeout_minutes`: the managed code job's time limit (revision
    /// 56, spec 220). Absent from the policy when the project names none: then
    /// it is [`CODE_TIMEOUT_MINUTES`].
    #[serde(rename = "codeTimeoutMinutes", skip_serializing_if = "Option::is_none")]
    pub code_timeout_minutes: Option<u64>,
    /// `ci.runner`: where every job of the two managed workflows runs
    /// (revision 33, spec 086).
    pub runner: Runner,
    /// `ci.extra_required_jobs`: jobs beyond the profile's that ci-gate
    /// requires, each a call of the project's own reusable workflow
    /// (revision 7).
    pub extra_required_jobs: Vec<ExtraJob>,
    /// `remote.*`: what the desired-state document declares beyond the
    /// profile's fixed expectations (revision 16, spec 012).
    #[serde(skip_serializing_if = "remote_is_empty")]
    pub remote: crate::remote_state::RemoteParameters,
}

/// `ci.runner` (spec 086 section 3.1): one runner name, or the labels a
/// runner must carry, kept as the operator wrote them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Runner {
    /// One runner name, such as `ubuntu-latest`.
    Name(String),
    /// One to eight labels, neither sorted nor deduplicated.
    Labels(Vec<String>),
}

impl Runner {
    /// The value as a `runs-on` carries it (section 3.2): a name bare, a
    /// list in flow form. The alphabet of section 3.1 needs no quoting.
    pub fn rendered(&self) -> String {
        match self {
            Runner::Name(name) => name.clone(),
            Runner::Labels(labels) => format!("[{}]", labels.join(", ")),
        }
    }

    /// Whether this is the hosted runner an absent parameter renders.
    pub fn is_default(&self) -> bool {
        matches!(self, Runner::Name(name) if name == DEFAULT_RUNNER)
    }

    /// The remote obligation a runner other than the default adds (section
    /// 3.3): what the managed jobs assume of it, which nothing here checks.
    pub fn obligation(&self) -> Option<String> {
        (!self.is_default()).then(|| format!("the managed jobs run on `runs-on: {}` (ci.runner) and assume of that runner what a hosted {DEFAULT_RUNNER} image provides and nothing here checks: Linux on x86-64 or aarch64, because the pinned tools of revision 35 are Linux builds for those two machines, each verified by digest; bash, git, curl, tar, jq, sha256sum and gh on the path, and a Rust toolchain installable by rustup; a clean checkout directory for each job; and, for a self-hosted runner, that the repository does not run pull requests from forks on it, because a job on a self-hosted runner executes the pull request's code on a machine the owner keeps (spec 086)", self.rendered()))
    }
}

/// Validate `ci.runner` (spec 086 section 3.1). The closed alphabet is what
/// lets the value reach a workflow without quoting: it carries no expression,
/// space, quote or line break.
fn runner(value: &serde_json::Value) -> Result<Runner, String> {
    let entry = |which: &str, v: &str| {
        let ok = (1..=MAX_RUNNER_ENTRY).contains(&v.len())
            && v.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if ok {
            Ok(v.to_string())
        } else {
            Err(format!(
                "ci.runner {which} {v:?} is not 1 to {MAX_RUNNER_ENTRY} characters of ASCII letters, digits, `.`, `_` and `-`"
            ))
        }
    };
    match value {
        serde_json::Value::String(name) => {
            if name == "-" {
                return Err(
                    "ci.runner name \"-\" is refused: a lone hyphen after `runs-on:` is not a YAML scalar"
                        .to_string(),
                );
            }
            entry("name", name).map(Runner::Name)
        }
        serde_json::Value::Array(list) => {
            if list.is_empty() || list.len() > MAX_RUNNER_LABELS {
                return Err(format!(
                    "ci.runner lists {} labels; a list carries 1 to {MAX_RUNNER_LABELS}",
                    list.len()
                ));
            }
            let mut labels = Vec::new();
            for (i, item) in list.iter().enumerate() {
                let which = format!("label {}", i + 1);
                let v = item
                    .as_str()
                    .ok_or_else(|| format!("ci.runner {which} is not a string"))?;
                labels.push(entry(&which, v)?);
            }
            Ok(Runner::Labels(labels))
        }
        _ => Err(format!(
            "ci.runner must be one runner name or a list of 1 to {MAX_RUNNER_LABELS} runner labels"
        )),
    }
}

/// A job-level `runs-on:` line of a managed workflow, up to its value.
const JOB_RUNS_ON: &str = "    runs-on:";

/// The one runner every job-level `runs-on` of `text` names, when each value
/// reads under section 3.1 and all agree (spec 086 section 3.4). A value is
/// read as the profile writes one: a bare name, or bare labels in flow form.
fn written_runner(text: &str) -> Option<Runner> {
    let mut found: Option<Runner> = None;
    for value in text.lines().filter_map(|l| l.strip_prefix(JOB_RUNS_ON)) {
        let value = value.trim();
        let json = match value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            Some(inner) => serde_json::json!(inner.split(',').map(str::trim).collect::<Vec<_>>()),
            None => serde_json::json!(value),
        };
        let one = runner(&json).ok()?;
        if found.as_ref().is_some_and(|f| *f != one) {
            return None;
        }
        found = Some(one);
    }
    found
}

/// `text` with every job-level `runs-on` value replaced by `value`.
fn with_runner(text: &str, value: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            if line.starts_with(JOB_RUNS_ON) {
                let end = if line.ends_with('\n') { "\n" } else { "" };
                format!("{JOB_RUNS_ON} {value}{end}")
            } else {
                line.to_string()
            }
        })
        .collect()
}

/// The two normalizations of spec 086 section 3.4: comment lines removed,
/// and every job-level `runs-on` value replaced by one fixed token.
fn without_runner_and_comments(text: &str) -> String {
    with_runner(text, "{runner}")
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn remote_is_empty(r: &crate::remote_state::RemoteParameters) -> bool {
    *r == crate::remote_state::RemoteParameters::default()
}

/// The required code surface. External projects supply both local qualification
/// and a reusable CI workflow; neither selection disables the required job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Code {
    /// The existing locked Rust workspace checks.
    Rust,
    /// Project-owned code checks, including platform suites in the workflow.
    External {
        /// A direct reusable workflow under `.github/workflows/`.
        workflow: String,
        /// A contained executable repository-relative script.
        script: String,
    },
}

/// The keys whose workflows the two earlier callers of [`workflow_path`]
/// validate, as their refusals have always named them.
const CALLED_KEYS: &str = "ci.code or ci.extra_required_jobs";

fn workflow_path(key: &str, workflow: &str) -> Result<(), String> {
    let name = workflow.strip_prefix(WORKFLOW_DIR).unwrap_or("");
    let wf_ok = safe_path_chars(workflow)
        && !name.is_empty()
        && !name.contains('/')
        && !name.starts_with('.')
        && (name.ends_with(".yml") || name.ends_with(".yaml"));
    if !wf_ok {
        return Err(format!(
            "{key}: `{workflow}` is not a workflow file directly under {WORKFLOW_DIR}"
        ));
    }
    if Profile::registered()
        .templates
        .iter()
        .any(|t| t.path == workflow)
    {
        return Err(format!(
            "{key}: `{workflow}` is a workflow the profile renders"
        ));
    }
    Ok(())
}

/// What a called workflow must be once it is a regular file contained in the
/// target: `on: workflow_call` and a nonempty `jobs`, read by the one YAML
/// reader (spec 045). `key` names the parameter in a refusal. A missing,
/// linked or escaping file is not judged here: it stays an unmet
/// prerequisite of the plan.
fn reusable_workflow(root: &Path, key: &str, workflow: &str) -> Result<(), String> {
    // Missing, linked or escaping project inputs remain unmet
    // prerequisites. Never parse bytes outside the target to decide
    // whether a profile can be installed inside it.
    let path = root.join(workflow);
    let contained = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file())
        && path
            .canonicalize()
            .ok()
            .zip(root.canonicalize().ok())
            .is_some_and(|(p, r)| p.starts_with(r));
    if !contained {
        return Ok(());
    }
    // Spec 045 section 3.1: the one YAML reader the adopted
    // producer carries. Bytes that are not UTF-8 are as invalid
    // as they were to the previous reader, under the same refusal.
    let bytes = std::fs::read(root.join(workflow)).map_err(|e| format!("{key} unreadable: {e}"))?;
    let text = String::from_utf8(bytes).map_err(|e| format!("{key} invalid YAML: {e}"))?;
    let document = yaml::parse(&text).map_err(|e| format!("{key} invalid YAML: {e}"))?;
    // Spec 045 section 3.2: `workflow_call` as a string, a
    // sequence entry or a mapping key; an absent `on` or a
    // non-mapping document declares nothing.
    let call = match document.get("on") {
        Some(YamlValue::String(name)) => name == "workflow_call",
        Some(YamlValue::Sequence(names)) => names
            .iter()
            .any(|name| name.as_str() == Some("workflow_call")),
        Some(on @ YamlValue::Mapping(_)) => on.get("workflow_call").is_some(),
        _ => false,
    };
    if !call
        || document
            .get("jobs")
            .and_then(YamlValue::as_mapping)
            .is_none_or(|jobs| jobs.is_empty())
    {
        return Err(format!(
            "{key} needs structured on: workflow_call and nonempty jobs"
        ));
    }
    Ok(())
}

/// `ci.supply_chain` (spec 140 section 3.1): what the required supply-chain
/// job runs. The declaration alone chooses it; nothing about the target's
/// files does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SupplyChain {
    /// Revision 39's job: cargo-deny, cargo-audit and cargo-vet, with the
    /// `deny.toml` prerequisite of spec 044.
    Cargo,
    /// A job that installs nothing, says the check is off and passes.
    None,
    /// A call of the project's own reusable workflow.
    External {
        /// A direct reusable workflow under `.github/workflows/`.
        workflow: String,
    },
}

impl SupplyChain {
    /// The word the policy records as `jobs.supply-chain.mode`.
    pub fn mode(&self) -> &'static str {
        match self {
            SupplyChain::Cargo => "cargo",
            SupplyChain::None => "none",
            SupplyChain::External { .. } => "external",
        }
    }

    /// The workflow an `external` selection calls.
    pub fn workflow(&self) -> Option<&str> {
        match self {
            SupplyChain::External { workflow } => Some(workflow),
            _ => None,
        }
    }
}

/// Validate `ci.supply_chain` (spec 140 section 3.1, R-1): an object whose
/// `kind` is `cargo`, `none` or `external`; the first two carry no other
/// key, and `external` carries exactly `workflow`, validated as `ci.code`'s
/// workflow is. Every refusal names the key and the reason.
fn supply_chain_selection(root: &Path, value: &serde_json::Value) -> Result<SupplyChain, String> {
    const KEY: &str = "ci.supply_chain";
    let obj = value
        .as_object()
        .ok_or_else(|| format!("{KEY} must be an object with a kind"))?;
    match obj.get("kind").and_then(|v| v.as_str()) {
        Some("cargo") if obj.len() == 1 => Ok(SupplyChain::Cargo),
        Some("none") if obj.len() == 1 => Ok(SupplyChain::None),
        Some("external") => {
            if obj.len() != 2 || !obj.contains_key("workflow") {
                return Err(format!("{KEY} external needs exactly kind and workflow"));
            }
            let workflow = obj
                .get("workflow")
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("{KEY}.workflow must be a string"))?;
            workflow_path(KEY, workflow)?;
            reusable_workflow(root, "ci.supply_chain.workflow", workflow)?;
            Ok(SupplyChain::External {
                workflow: workflow.into(),
            })
        }
        _ => Err(format!(
            "{KEY}.kind must be cargo, none or external; cargo and none have no additional fields"
        )),
    }
}

fn code_selection(root: &Path, value: &serde_json::Value) -> Result<Code, String> {
    let obj = value.as_object().ok_or("ci.code must be an object")?;
    match obj.get("kind").and_then(|v| v.as_str()) {
        Some("rust") if obj.len() == 1 => Ok(Code::Rust),
        Some("external") => {
            if obj.len() != 3
                || obj
                    .keys()
                    .any(|k| !["kind", "workflow", "script"].contains(&k.as_str()))
            {
                return Err("ci.code external needs exactly kind, workflow and script".into());
            }
            let workflow = obj
                .get("workflow")
                .and_then(|v| v.as_str())
                .ok_or("ci.code.workflow must be a string")?;
            workflow_path(CALLED_KEYS, workflow)?;
            reusable_workflow(root, "ci.code.workflow", workflow)?;
            let script = obj
                .get("script")
                .and_then(|v| v.as_str())
                .ok_or("ci.code.script must be a string")?;
            if !safe_path_chars(script)
                || script.contains("..")
                || script.starts_with('/')
                || script.starts_with('-')
                || script.ends_with('/')
            {
                return Err("ci.code.script must be a plain repository-relative path".into());
            }
            if Profile::registered()
                .templates
                .iter()
                .any(|t| t.path == script)
                || script == POLICY_PATH
            {
                return Err("ci.code.script cannot be a profile-owned file".into());
            }
            Ok(Code::External {
                workflow: workflow.into(),
                script: script.into(),
            })
        }
        _ => Err("ci.code.kind must be rust or external; rust has no additional fields".into()),
    }
}

/// One declared extra required job (revision 7): a job id the rendered
/// workflow defines as a call of the project's reusable workflow, which
/// ci-gate needs and the policy requires on every event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtraJob {
    /// The job id, in the rendered `statecraft-ci.yml`.
    pub job: String,
    /// The reusable workflow it calls, repository-relative, directly under
    /// `.github/workflows/`.
    pub workflow: String,
}

/// Validate `ci.extra_required_jobs`: a list of `{"job", "workflow"}`
/// objects. A job id is GitHub's job-id shape, unique, and none of the
/// profile's own; a workflow is an existing `.yml` or `.yaml` file directly
/// under `.github/workflows/`, and not one the profile renders.
fn extra_required_jobs(root: &Path, value: &serde_json::Value) -> Result<Vec<ExtraJob>, String> {
    const KEY: &str = "ci.extra_required_jobs";
    let list = value
        .as_array()
        .ok_or_else(|| format!("{KEY} must be a list of {{\"job\", \"workflow\"}} objects"))?;
    let mut out: Vec<ExtraJob> = Vec::new();
    for item in list {
        let obj = item
            .as_object()
            .ok_or_else(|| format!("{KEY} entries must be {{\"job\", \"workflow\"}} objects"))?;
        if let Some(other) = obj.keys().find(|k| *k != "job" && *k != "workflow") {
            return Err(format!("{KEY}: unknown key `{other}`"));
        }
        let field = |name: &str| {
            obj.get(name)
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("{KEY} entries need a string `{name}`"))
        };
        let (job, workflow) = (field("job")?, field("workflow")?);
        let job_ok = job.len() <= 100
            && job
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && job
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
        if !job_ok {
            return Err(format!("{KEY}: `{job}` is not a GitHub job id"));
        }
        if PROFILE_JOB_IDS.contains(&job) {
            return Err(format!("{KEY}: `{job}` is a job the profile renders"));
        }
        if out.iter().any(|e| e.job == job) {
            return Err(format!("{KEY}: `{job}` is declared twice"));
        }
        workflow_path(CALLED_KEYS, workflow)?;
        if !root.join(workflow).is_file() {
            return Err(format!(
                "{KEY}: `{workflow}` does not exist; write the reusable workflow (on: workflow_call) first"
            ));
        }
        out.push(ExtraJob {
            job: job.to_string(),
            workflow: workflow.to_string(),
        });
    }
    Ok(out)
}

/// Revision 24 (spec 067): whether a push to the default branch is a
/// post-merge push, the queue being required by the declared parameters.
pub fn post_merge_push(profile: &Profile, params: &Parameters) -> bool {
    post_merge_at(profile.revision, params)
}

fn post_merge_at(revision: u32, params: &Parameters) -> bool {
    revision >= POST_MERGE_SINCE
        && params
            .remote
            .merge_queue
            .as_ref()
            .is_some_and(|q| q.required)
}

/// Whether the reusable workflow at `workflow` declares the boolean
/// `post_merge` input under `on: workflow_call` (spec 067 section 3.4).
fn declares_post_merge(root: &Path, workflow: &str) -> bool {
    let Some(document) = std::fs::read_to_string(root.join(workflow))
        .ok()
        .and_then(|text| yaml::parse(&text).ok())
    else {
        return false;
    };
    document
        .get("on")
        .and_then(|on| on.get("workflow_call"))
        .and_then(|call| call.get("inputs"))
        .and_then(|inputs| inputs.get(POST_MERGE_INPUT))
        .and_then(|input| input.get("type"))
        .and_then(YamlValue::as_str)
        == Some("boolean")
}

/// A job's concurrency block (revision 18, specs 058 and 059): one group per
/// pull request and job, cancelled by a newer push; a push and a merge-queue
/// entry get a group of their own run.
fn job_concurrency(job: &str) -> String {
    format!(
        "    concurrency:\n      group: statecraft-ci-${{{{ github.event_name == 'pull_request' && format('pr-{{0}}', github.event.pull_request.number) || github.run_id }}}}-{job}\n      cancel-in-progress: ${{{{ github.event_name == 'pull_request' }}}}\n"
    )
}

/// Revision 24 (spec 067): a job that needs preflight still runs on a
/// post-merge push, where preflight is skipped.
const AFTER_PREFLIGHT_IF: &str = "    if: ${{ !cancelled() && (needs.preflight.result == 'success' || github.event_name == 'push') }}\n";

/// Revision 24 (spec 067): the input a called workflow receives, true on a
/// post-merge push.
fn post_merge_with() -> String {
    format!("    with:\n      {POST_MERGE_INPUT}: ${{{{ github.event_name == 'push' }}}}\n")
}

/// Spec 172: where the pull request's gate finds no owner signature, the acts
/// that may stand in its place.
const CELL_ACTS_PULL_REQUEST: &str = r#"  elif review_record "$HEAD_SHA" && cell_acts_admit "$pr_number" "$HEAD_SHA" "${GITHUB_BASE_REF:-}" "$BASE_SHA" "$HEAD_SHA" \
    "$(if [ "$review_answered" = true ]; then echo answered; else echo "$review_result"; fi)" "$work/own-record/ai-review-evidence.json"; then
    say "owner act: verified for #${pr_number} at ${HEAD_SHA} (${signed_acts})"
"#;

/// Spec 172: the same in the merge queue, over the queued pull request's head.
const CELL_ACTS_MERGE_GROUP: &str = r#"  elif cell_acts_admit "$pr" "$pr_head" "$pr_base_ref" "$BASE_SHA" "$HEAD_SHA" \
    "$(recorded_unanswered "$pr" "$pr_head")" "$work/record/ai-review-evidence.json"; then
    say "owner act: verified for #${pr} at ${pr_head} (${signed_acts})"
"#;

/// Revision 25 (spec 069): the managed code job's free-disk step, rendered
/// before the build. It never fails the job; the two `df` lines are the
/// evidence of what it freed.
fn free_disk_step(post_merge: bool) -> String {
    let when = if post_merge {
        "        if: github.event_name != 'push' || steps.cargo-cache.outputs.cache-hit != 'true'\n"
    } else {
        ""
    };
    format!(
        "      - name: Free runner disk\n{when}        run: |\n          df -h /\n          {FREE_DISK_COMMAND}\n          df -h /\n"
    )
}

/// `ci.code.environment` (spec 159 section 3.1): 1 to
/// [`MAX_ENVIRONMENT_PORTS`] distinct TCP ports, each 1 to 65535.
fn code_environment(value: &serde_json::Value) -> Result<Vec<u16>, String> {
    const KEY: &str = "ci.code.environment";
    let list = value
        .as_array()
        .ok_or_else(|| format!("{KEY} must be a list of TCP port numbers"))?;
    if list.is_empty() || list.len() > MAX_ENVIRONMENT_PORTS {
        return Err(format!(
            "{KEY} declares {} ports; it declares 1 to {MAX_ENVIRONMENT_PORTS}, and a project that declares none omits it",
            list.len()
        ));
    }
    let mut out: Vec<u16> = Vec::new();
    for item in list {
        let port = item
            .as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .filter(|n| *n != 0)
            .ok_or_else(|| {
                format!("{KEY} entry {item} is not a TCP port number from 1 to 65535")
            })?;
        if out.contains(&port) {
            return Err(format!("{KEY} declares port {port} twice"));
        }
        out.push(port);
    }
    Ok(out)
}

/// The script both environment steps run (spec 159 sections 3.1 and 3.2):
/// each line of `/proc/net/tcp` and `/proc/net/tcp6` after the header is read
/// as the boundary's `listener_in` reads it, and the first LISTEN socket on a
/// declared port, an unreadable table or a malformed line writes one
/// annotation and exits 1. `when` is where in the job the step stands.
/// Rendered at the indentation of a step's `run:` block.
fn environment_script(ports: &[u16], when: &str) -> String {
    let ports = ports
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        r#"          ports="{ports}"
          fail() {{
            echo "::error title=environment failure::environment failure: $1 {when}. The runner, not this change, failed: ci.code.environment declares the ports this repository's tests refuse to run beside a listener on, so they would fail for the runner. Rerun the failed job."
            exit 1
          }}
          for table in tcp tcp6; do
            file="/proc/net/${{table}}"
            if ! data=$(cat "$file" 2>&1); then
              fail "this runner's ${{file}} cannot be read (${{data}}), so whether it has a ${{table}} listener on a declared port cannot be known"
            fi
            n=0
            while IFS= read -r line; do
              n=$((n + 1))
              [ "$n" -gt 1 ] || continue
              read -r _ addr _ state _ _ _ uid _ <<< "$line"
              malformed="this runner's ${{file}} line ${{n}} is not a socket table line, so whether it has a ${{table}} listener on a declared port cannot be known"
              [ -n "$uid" ] || fail "$malformed"
              hex=${{addr##*:}}
              case "$hex" in ''|?????*|*[!0-9A-Fa-f]*) fail "$malformed" ;; esac
              case "$uid" in *[!0-9]*) fail "$malformed" ;; esac
              port=$((16#$hex))
              [ "$state" = 0A ] || continue
              for p in $ports; do
                if [ "$port" -eq "$p" ]; then
                  fail "this runner has a ${{table}} listener on port ${{port}} (UID ${{uid}})"
                fi
              done
            done < <(printf '%s\n' "$data")
          done
          echo "no ${{ports// /, }} listener in /proc/net/tcp or /proc/net/tcp6 {when}"
"#
    )
}

/// Revision 46 (spec 159): the code job's environment step, rendered after
/// checkout, and its failure-only repeat, rendered last; both empty when
/// `ci.code.environment` declares no port.
fn environment_steps(ports: &[u16]) -> (String, String) {
    if ports.is_empty() {
        return (String::new(), String::new());
    }
    let before = format!(
        "      # Revision 46 (spec 159): a runner that already holds a listener on a\n      # port ci.code.environment declares fails here, before anything is\n      # built, as an environment failure; the boundary and every test are\n      # unchanged, and the rerun stays the operator's act.\n      - name: Check the runner environment\n        id: runner-environment\n        if: runner.os == 'Linux'\n        run: |\n{}",
        environment_script(ports, "before the build")
    );
    let after = format!(
        "      # Revision 46 (spec 159): when the job failed after the environment\n      # step passed, a listener that started during the job is named. The\n      # job has already failed; this step never changes its result.\n      - name: Check the runner environment after a failure\n        if: failure() && runner.os == 'Linux' && steps.runner-environment.outcome == 'success'\n        run: |\n{}",
        environment_script(ports, "during the job")
    );
    (before, after)
}

/// The rendered jobs and `needs` entries for the declared extra jobs: empty
/// when none is declared, so a project without any renders what it did.
/// Under a post-merge push (revision 24) each is called with `post_merge`.
fn extra_job_text(jobs: &[ExtraJob], post_merge: bool) -> (String, String) {
    let defs = jobs
        .iter()
        .map(|e| {
            format!(
                "\n  {job}:\n    name: {job}\n    needs: [preflight]\n{when}{concurrency}    uses: ./{wf} # zizmor: ignore[self-repository]\n{with}",
                job = e.job,
                wf = e.workflow,
                concurrency = job_concurrency(&e.job),
                when = if post_merge { AFTER_PREFLIGHT_IF } else { "" },
                with = if post_merge { post_merge_with() } else { String::new() },
            )
        })
        .collect();
    let needs = jobs.iter().map(|e| format!(", {}", e.job)).collect();
    (defs, needs)
}

impl Parameters {
    fn defaults(default_branch: String, exclude: Vec<String>) -> Parameters {
        Parameters {
            code: Code::Rust,
            supply_chain: SupplyChain::Cargo,
            extra_checks: Vec::new(),
            default_branch,
            diff_cap: DEFAULT_DIFF_CAP,
            context_tokens: DEFAULT_CONTEXT_TOKENS,
            max_calls: DEFAULT_MAX_CALLS,
            deletion_cap: DEFAULT_DELETION_CAP,
            exclude,
            context_paths: Vec::new(),
            release_branch_pattern: DEFAULT_RELEASE_PATTERN.to_string(),
            code_owners: Vec::new(),
            enforce_coverage: false,
            authored_content: None,
            authored_content_text: false,
            gate_each_commit: false,
            require_signed_commits: false,
            require_default_base: true,
            fail_on_unresolved: true,
            require_ratified: true,
            owner_signers: Vec::new(),
            spec_records: Vec::new(),
            approval_app: None,
            cell_acts: None,
            bump_labels: None,
            free_disk: false,
            code_environment: Vec::new(),
            code_timeout_minutes: None,
            runner: Runner::Name(DEFAULT_RUNNER.to_string()),
            extra_required_jobs: Vec::new(),
            remote: crate::remote_state::RemoteParameters::default(),
        }
    }
}

/// Why a `review.context_paths` entry is refused, or `None` when it is a
/// literal repository-relative name (spec 041 section 3.1). The rendered
/// review applies the same rule at run time.
pub fn context_path_refusal(path: &str) -> Option<&'static str> {
    if path.is_empty() {
        return Some("is empty");
    }
    if path.starts_with('/') {
        return Some("is absolute");
    }
    if path.starts_with('-') {
        return Some("starts with a hyphen");
    }
    if !path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))
    {
        return Some("contains a character outside letters, digits, `_`, `-`, `.` and `/`");
    }
    for segment in path.split('/') {
        match segment {
            "" => return Some("has an empty segment"),
            "." | ".." => return Some("has a `.` or `..` segment"),
            ".git" => return Some("names a `.git` path"),
            _ => {}
        }
    }
    if path.starts_with(".statecraft/state/") || path.starts_with(".statecraft/derived/") {
        return Some("is a runtime or derived path");
    }
    None
}

fn safe_path_chars(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
}

/// The derived directory `text`, a `spec-spine.toml`, declares, read as the
/// policy-isolation guard of revision 31 reads it at the merge base (spec
/// 077; spec 088 section 3.4): the first line of the `[layout]` table of the
/// form `derived_dir = "<value>"`, with optional spaces and an optional
/// trailing comment. `None` when there is no `[layout]` table or no such
/// line.
fn declared_derived_dir(text: &str) -> Option<&str> {
    let blank = |c: char| c == ' ' || c == '\t';
    let mut table = String::new();
    for line in text.split('\n') {
        let body = line.trim_start_matches(blank);
        if body.starts_with('[') {
            table = line.chars().filter(|c| !blank(*c)).collect();
            if let Some(comment) = table.find('#') {
                table.truncate(comment);
            }
            continue;
        }
        if table != "[layout]" {
            continue;
        }
        let value = body
            .strip_prefix("derived_dir")
            .and_then(|rest| rest.trim_start_matches(blank).strip_prefix('='))
            .and_then(|rest| rest.trim_start_matches(blank).strip_prefix('"'))
            .and_then(|rest| rest.split_once('"'))
            .filter(|(_, tail)| {
                let tail = tail.trim_start_matches(blank);
                tail.is_empty() || tail.starts_with('#')
            });
        if let Some((value, _)) = value {
            return Some(value);
        }
    }
    None
}

/// The derived directory a `spec-spine.toml` declares, read as
/// [`target_derived_dir`] reads it: spec 085 section 3.4 bounds the
/// completion commit by the base's.
#[must_use]
pub fn derived_dir_of(spec_spine_toml: Option<&str>) -> &str {
    target_derived_dir(spec_spine_toml)
}

/// The derived directory the target declares: its `spec-spine.toml`'s, and
/// spec-spine's own default when that names none.
fn target_derived_dir(spec_spine_toml: Option<&str>) -> &str {
    spec_spine_toml
        .and_then(declared_derived_dir)
        .unwrap_or(SPINE_DEFAULT_DERIVED)
}

/// Whether `value` is one `review.exclude` entry: a repository-relative
/// prefix of the closed alphabet.
fn exclude_entry(value: &str) -> bool {
    safe_path_chars(value) && !value.contains("..") && !value.starts_with('/')
}

/// The value of an absent `review.exclude` at `revision` (spec 088 section
/// 3.4): from revision 34 the derived directory the target declares,
/// validated as an entry is; before it, the one path every earlier revision
/// rendered. A `block` that names `review.exclude` does not use the default,
/// so a declaration that is no entry refuses only where it would be one.
fn default_exclusion(
    revision: u32,
    spec_spine_toml: Option<&str>,
    block: &BTreeMap<String, serde_json::Value>,
) -> Result<String, String> {
    if revision < DECLARED_EXCLUDE_SINCE {
        return Ok(crate::project::DERIVED.to_string());
    }
    let dir = target_derived_dir(spec_spine_toml);
    if !block.contains_key("review.exclude") && !exclude_entry(dir) {
        return Err(format!(
            "review.exclude: its default is the derived_dir spec-spine.toml declares, and `{dir}` is not a repository-relative prefix; correct spec-spine.toml or declare review.exclude"
        ));
    }
    Ok(dir.to_string())
}

/// The declared derived directory, when `review.exclude` leaves it in the
/// review: no entry is it or a directory above it (spec 088 section 3.4).
/// The default always covers it, so this names only a value that was
/// recorded or supplied.
fn uncovered_derived(
    revision: u32,
    spec_spine_toml: Option<&str>,
    params: &Parameters,
) -> Option<String> {
    let dir = target_derived_dir(spec_spine_toml);
    if revision < DECLARED_EXCLUDE_SINCE || !exclude_entry(dir) {
        return None;
    }
    let dir = dir.trim_end_matches('/');
    let covered = params.exclude.iter().any(|prefix| {
        dir.strip_prefix(prefix.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    });
    (!covered).then(|| dir.to_string())
}

/// A recorded selection's parameters as its revision renders them: the
/// default of `review.exclude` is the one that revision gives the target
/// (spec 088 section 3.4), then [`parameters`]. For a reader of a project
/// that is already set up, which has the recorded revision and block and not
/// a plan.
///
/// # Errors
///
/// Everything [`parameters`] refuses. Also, from revision 34, a block that
/// leaves `review.exclude` unset while `spec-spine.toml` declares a derived
/// directory that is not a valid `review.exclude` entry.
pub fn effective_parameters(
    root: &Path,
    revision: u32,
    spec_spine_toml: Option<&str>,
    block: &BTreeMap<String, serde_json::Value>,
) -> Result<Parameters, String> {
    let default_exclude = default_exclusion(revision, spec_spine_toml, block)?;
    parameters(root, block, &default_exclude)
}

/// One entry of `governance.extra_checks` (spec 144 section 3.1): a verb of
/// [`EXTRA_CHECK_VERBS`] and the one argument that verb takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtraCheck {
    /// The spec-spine verb, as its capabilities document names it.
    pub verb: String,
    /// The request document, a plain repository-relative path.
    pub request: String,
}

/// Whether `path` is the plain repository-relative path spec 144 section 3.1
/// admits: only letters, digits, `.`, `_`, `-` and `/`; not absolute; not
/// beginning with `-`; no `..` segment and no empty one. The rendered gate
/// applies the same rule to what it reads at the base.
pub fn plain_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('-')
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "..")
}

/// `governance.extra_checks` (spec 144 section 3.1): one to
/// [`MAX_EXTRA_CHECKS`] objects, each exactly the keys its verb fixes. Every
/// other value refuses, because the rendered gate runs each entry as an
/// argument vector in a job that holds the gate's trust.
fn extra_checks(value: &serde_json::Value) -> Result<Vec<ExtraCheck>, String> {
    const KEY: &str = "governance.extra_checks";
    let list = value
        .as_array()
        .ok_or_else(|| format!("{KEY} must be a list of checks"))?;
    if list.is_empty() || list.len() > MAX_EXTRA_CHECKS {
        return Err(format!(
            "{KEY} names {} checks; it names 1 to {MAX_EXTRA_CHECKS}, and a project that runs none omits it",
            list.len()
        ));
    }
    let mut out: Vec<ExtraCheck> = Vec::new();
    for item in list {
        let entry = item
            .as_object()
            .ok_or_else(|| format!("{KEY} entries must be objects with a verb: `{item}`"))?;
        let verb = entry
            .get("verb")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{KEY} entry `{item}` needs a verb, a string"))?;
        if !EXTRA_CHECK_VERBS.contains(&verb) {
            return Err(format!(
                "{KEY}: `{verb}` is not a verb this profile runs; the closed list is {}",
                EXTRA_CHECK_VERBS.join(", ")
            ));
        }
        // `reference check`, the one verb, takes exactly `request`.
        if entry.len() != 2 || !entry.contains_key("request") {
            return Err(format!(
                "{KEY}: a `{verb}` entry has exactly the keys verb and request: `{item}`"
            ));
        }
        let request = entry["request"]
            .as_str()
            .ok_or_else(|| format!("{KEY}: the request of `{item}` must be a string"))?;
        if !plain_path(request) {
            return Err(format!(
                "{KEY}: the request `{request}` is not a plain repository-relative path (letters, digits, `.`, `_`, `-` and `/`; not absolute, not beginning with `-`, no `..` and no empty segment)"
            ));
        }
        let check = ExtraCheck {
            verb: verb.to_string(),
            request: request.to_string(),
        };
        if out.contains(&check) {
            return Err(format!("{KEY} names `{verb}` with `{request}` twice"));
        }
        out.push(check);
    }
    Ok(out)
}

/// The verbs the linked producer's capabilities document lists (spec-spine's
/// spec 170), as `reference check` is written.
fn producer_verbs() -> Result<std::collections::BTreeSet<String>, String> {
    Ok(spec_spine_core::capability_catalog()
        .map_err(|e| format!("the linked spec-spine's capabilities cannot be read: {e}"))?
        .operations
        .iter()
        .filter_map(|operation| operation.cli.as_ref())
        .map(|cli| cli.argv.join(" "))
        .collect())
}

/// The approval courier's App identity (spec 169 section 3.5).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ApprovalApp {
    /// Positive GitHub App id (spec 169 section 3.5).
    pub id: u64,
}

/// Admit exactly one positive integer id (spec 169 section 3.5).
fn approval_app(value: &serde_json::Value) -> Result<ApprovalApp, String> {
    value
        .as_object()
        .filter(|o| o.len() == 1)
        .and_then(|o| o.get("id"))
        .and_then(serde_json::Value::as_u64)
        .filter(|id| *id > 0)
        .map(|id| ApprovalApp { id })
        .ok_or_else(|| {
            "governance.approval_app must be exactly an object with one positive integer id".into()
        })
}

/// `governance.cell_acts` (spec 172 section 3.3), as the policy carries it.
/// Only a value [`cell_acts`] admitted is one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(transparent)]
pub struct CellActs(serde_json::Value);

impl CellActs {
    /// The parameter's own form: `root_set` for the policy's `rootSet`.
    pub fn input(&self) -> serde_json::Value {
        renamed(&self.0, "rootSet", "root_set")
    }
}

/// `v` with its member `from` named `to`.
fn renamed(v: &serde_json::Value, from: &str, to: &str) -> serde_json::Value {
    let mut v = v.clone();
    if let Some(m) = v.as_object_mut()
        && let Some(x) = m.remove(from)
    {
        m.insert(to.to_string(), x);
    }
    v
}

/// Admit what `act verify` reads from the policy and nothing else: both use
/// one parser (spec 172 section 3.3).
fn cell_acts(value: &serde_json::Value) -> Result<CellActs, String> {
    let refused = |why: String| format!("governance.cell_acts: {why}");
    if value.get("rootSet").is_some() {
        return Err(refused(
            "the unknown member rootSet; the root set's digest is root_set".into(),
        ));
    }
    let policy = renamed(value, "root_set", "rootSet");
    statecraft_envelope::cell_act::Pins::parse(&policy)
        .map_err(|why| refused(why.replace("rootSet", "root_set")))?;
    Ok(CellActs(policy))
}

/// `governance.spec_records` (spec 206 section 3.4): one to
/// [`MAX_SPEC_RECORDS`] section names as ci-gate reads them, each once. A name
/// ci-gate can never read, with space around it or its heading's number before
/// it, is refused rather than left without effect.
fn spec_records(value: &serde_json::Value) -> Result<Vec<String>, String> {
    const KEY: &str = "governance.spec_records";
    let list = value
        .as_array()
        .filter(|l| (1..=MAX_SPEC_RECORDS).contains(&l.len()))
        .ok_or_else(|| format!("{KEY} must be a list of 1 to {MAX_SPEC_RECORDS} section names"))?;
    let mut names: Vec<String> = Vec::new();
    for v in list {
        let name = v
            .as_str()
            .filter(|n| (1..=MAX_SPEC_RECORD).contains(&n.chars().count()))
            .filter(|n| {
                !n.chars()
                    .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
            })
            .ok_or_else(|| {
                format!("{KEY} entries must each be 1 to {MAX_SPEC_RECORD} characters on one line")
            })?;
        let number = name.split_once(". ").map(|(n, _)| n);
        if name.trim() != name
            || number.is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        {
            return Err(format!(
                "{KEY} names `{name}`; a section is named without its number and without space around it"
            ));
        }
        if name == "Verification" {
            return Err(format!(
                "{KEY} names Verification, whose commands ci-gate holds"
            ));
        }
        if names.iter().any(|n| n == name) {
            return Err(format!("{KEY} names `{name}` twice"));
        }
        names.push(name.to_string());
    }
    Ok(names)
}

/// `governance.owner_signers` (spec 119 section 3.1): one to
/// [`MAX_OWNER_SIGNERS`] SSH public keys, each exactly a key type from
/// [`OWNER_SIGNER_TYPES`], one space and the key's base64. An option, a
/// comment or any other text is refused, because the rendered gate writes
/// each entry into an allowed-signers line.
///
/// Spec 141 section 3.3 admits one option: exactly [`VERIFY_REQUIRED`] before
/// a key of a type in [`SECURITY_KEY_TYPES`]. The entry is kept with its
/// prefix, so the policy carries it, and a key pinned once with and once
/// without the prefix is the same key twice.
fn owner_signers(value: &serde_json::Value) -> Result<Vec<String>, String> {
    let list = value
        .as_array()
        .ok_or("governance.owner_signers must be a list of SSH public keys")?;
    if list.is_empty() || list.len() > MAX_OWNER_SIGNERS {
        return Err(format!(
            "governance.owner_signers pins {} keys; it pins 1 to {MAX_OWNER_SIGNERS}, and a project that pins none omits it",
            list.len()
        ));
    }
    let mut out: Vec<String> = Vec::new();
    for item in list {
        let v = item
            .as_str()
            .ok_or("governance.owner_signers entries must be strings")?;
        let (marked, bare) = match v.strip_prefix(VERIFY_REQUIRED) {
            Some(bare) => (true, bare),
            None => (false, v),
        };
        let shaped = bare.split_once(' ').is_some_and(|(kind, key)| {
            let body = key.trim_end_matches('=');
            OWNER_SIGNER_TYPES.contains(&kind)
                && (!marked || SECURITY_KEY_TYPES.contains(&kind))
                && !body.is_empty()
                && key.len() - body.len() <= 2
                && body
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/'))
        });
        if !shaped {
            return Err(format!(
                "governance.owner_signers entry `{v}` is not a key type and its base64, with no comment and no option but `verify-required` and one space before a security key (sk-ssh-ed25519@openssh.com or sk-ecdsa-sha2-nistp256@openssh.com)"
            ));
        }
        if out
            .iter()
            .any(|o| o.strip_prefix(VERIFY_REQUIRED).unwrap_or(o) == bare)
        {
            return Err(format!("governance.owner_signers names `{bare}` twice"));
        }
        out.push(v.to_string());
    }
    Ok(out)
}

/// Validate a project's `setup` parameters, filling defaults. An unknown key,
/// a value of the wrong type or out of bounds, or `jobs.<name>.enabled` for a
/// job the profile does not mark optional, refuses the plan.
pub fn parameters(
    root: &Path,
    block: &BTreeMap<String, serde_json::Value>,
    derived_dir: &str,
) -> Result<Parameters, String> {
    let mut p = Parameters::defaults(
        remote_head(root).unwrap_or_else(|| "main".to_string()),
        vec![derived_dir.trim_end_matches('/').to_string()],
    );
    let jobs = jobs();
    let flag = |key: &str, value: &serde_json::Value| {
        value
            .as_bool()
            .ok_or_else(|| format!("{key} must be true or false"))
    };
    let bounded = |key: &str, value: &serde_json::Value, (lo, hi): (u64, u64)| {
        let v = value
            .as_u64()
            .ok_or_else(|| format!("{key} must be a positive integer"))?;
        if v < lo || v > hi {
            return Err(format!("{key} {v} is outside {lo}..={hi}"));
        }
        Ok::<u64, String>(v)
    };
    for (key, value) in block {
        match key.as_str() {
            "governance.enforce_coverage" => p.enforce_coverage = flag(key, value)?,
            "governance.authored_content_text" => p.authored_content_text = flag(key, value)?,
            "governance.gate_each_commit" => p.gate_each_commit = flag(key, value)?,
            "governance.require_signed_commits" => p.require_signed_commits = flag(key, value)?,
            "governance.require_default_base" => p.require_default_base = flag(key, value)?,
            "governance.fail_on_unresolved" => p.fail_on_unresolved = flag(key, value)?,
            "governance.require_ratified" => p.require_ratified = flag(key, value)?,
            "governance.owner_signers" => p.owner_signers = owner_signers(value)?,
            "governance.spec_records" => p.spec_records = spec_records(value)?,
            "governance.approval_app" => p.approval_app = Some(approval_app(value)?),
            "governance.cell_acts" => p.cell_acts = Some(cell_acts(value)?),
            "remote.authoring_apps" => {
                p.remote.authoring_apps = Some(crate::remote_state::authoring_apps(value)?)
            }
            "review.context_tokens" => {
                p.context_tokens = bounded(key, value, CONTEXT_TOKENS_RANGE)?
            }
            "review.max_calls" => p.max_calls = bounded(key, value, MAX_CALLS_RANGE)?,
            "review.deletion_cap" => p.deletion_cap = bounded(key, value, DELETION_CAP_RANGE)?,
            "ci.code" => p.code = code_selection(root, value)?,
            "ci.supply_chain" => p.supply_chain = supply_chain_selection(root, value)?,
            "governance.extra_checks" => p.extra_checks = extra_checks(value)?,
            "ci.code.free_disk" => p.free_disk = flag(key, value)?,
            "ci.code.environment" => p.code_environment = code_environment(value)?,
            "ci.code.timeout_minutes" => {
                p.code_timeout_minutes = Some(bounded(key, value, CODE_TIMEOUT_RANGE)?)
            }
            "ci.runner" => p.runner = runner(value)?,
            "ci.extra_required_jobs" => p.extra_required_jobs = extra_required_jobs(root, value)?,
            "remote.merge_queue" => {
                p.remote.merge_queue = Some(crate::remote_state::merge_queue(value)?)
            }
            "remote.exception_reviewers" => {
                p.remote.exception_reviewers =
                    Some(crate::remote_state::exception_reviewers(value)?)
            }
            "remote.custom_properties" => {
                p.remote.custom_properties = Some(crate::remote_state::custom_properties(value)?)
            }
            "review.bump_labels" => {
                let v = value
                    .as_str()
                    .filter(|v| plain_path(v))
                    .ok_or("review.bump_labels must be the repository-relative path of one file")?;
                p.bump_labels = Some(v.to_string());
            }
            "governance.authored_content" => {
                let v = value
                    .as_str()
                    .ok_or("governance.authored_content must be a repository-relative path")?;
                if !safe_path_chars(v)
                    || v.contains("..")
                    || v.starts_with('/')
                    || v.starts_with('-')
                    || v.ends_with('/')
                {
                    return Err(format!(
                        "governance.authored_content `{v}` is not a repository-relative path"
                    ));
                }
                p.authored_content = Some(v.to_string());
            }
            "default_branch" => {
                let v = value.as_str().ok_or("default_branch must be a string")?;
                if !safe_path_chars(v)
                    || v.contains("..")
                    || v.starts_with('-')
                    || v.starts_with('/')
                {
                    return Err(format!("default_branch `{v}` is not a plain ref name"));
                }
                p.default_branch = v.to_string();
            }
            "review.diff_cap" => {
                let v = value
                    .as_u64()
                    .ok_or("review.diff_cap must be a positive integer")?;
                if v == 0 || v > MAX_DIFF_CAP {
                    return Err(format!("review.diff_cap {v} is outside 1..={MAX_DIFF_CAP}"));
                }
                p.diff_cap = v;
            }
            "review.context_paths" => {
                let list = value
                    .as_array()
                    .ok_or("review.context_paths must be a list of repository-relative paths")?;
                if list.len() > MAX_CONTEXT_PATHS {
                    return Err(format!(
                        "review.context_paths names {} paths, over the {MAX_CONTEXT_PATHS} allowed",
                        list.len()
                    ));
                }
                let mut out: Vec<String> = Vec::new();
                for item in list {
                    let v = item
                        .as_str()
                        .ok_or("review.context_paths entries must be strings")?;
                    if let Some(why) = context_path_refusal(v) {
                        return Err(format!("review.context_paths entry `{v}` {why}"));
                    }
                    if out.iter().any(|o| o == v) {
                        return Err(format!("review.context_paths names `{v}` twice"));
                    }
                    out.push(v.to_string());
                }
                out.sort();
                p.context_paths = out;
            }
            "review.exclude" => {
                let list = value
                    .as_array()
                    .ok_or("review.exclude must be a list of path prefixes")?;
                let mut out = Vec::new();
                for item in list {
                    let v = item
                        .as_str()
                        .ok_or("review.exclude entries must be strings")?;
                    if !exclude_entry(v) {
                        return Err(format!(
                            "review.exclude entry `{v}` is not a repository-relative prefix"
                        ));
                    }
                    out.push(v.trim_end_matches('/').to_string());
                }
                p.exclude = out;
            }
            "release.branch_pattern" => {
                let v = value
                    .as_str()
                    .ok_or("release.branch_pattern must be a string")?;
                let ok = !v.is_empty()
                    && v.chars().all(|c| {
                        c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | '*' | '?')
                    });
                if !ok {
                    return Err(format!("release.branch_pattern `{v}` is not a ref glob"));
                }
                p.release_branch_pattern = v.to_string();
            }
            "review.code_owners" => {
                let list = value
                    .as_array()
                    .ok_or("review.code_owners must be a list of @handles")?;
                let mut out = Vec::new();
                for item in list {
                    let v = item
                        .as_str()
                        .ok_or("review.code_owners entries must be strings")?;
                    let body = v.strip_prefix('@').unwrap_or("");
                    let ok = !body.is_empty()
                        && body
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/'));
                    if !ok {
                        return Err(format!("review.code_owners entry `{v}` is not an @handle"));
                    }
                    out.push(v.to_string());
                }
                p.code_owners = out;
            }
            other => {
                if let Some(job) = other
                    .strip_prefix("jobs.")
                    .and_then(|r| r.strip_suffix(".enabled"))
                {
                    let optional = jobs[job]["optional"].as_bool();
                    return Err(match optional {
                        None => format!("jobs.{job}.enabled names no job of this profile"),
                        Some(_) => format!(
                            "jobs.{job}.enabled: `{job}` is not optional in revision {REVISION}"
                        ),
                    });
                }
                return Err(format!("unknown setup parameter `{other}`"));
            }
        }
    }
    if p.free_disk && matches!(p.code, Code::External { .. }) {
        return Err(
            "ci.code.free_disk applies to the managed code job, which an external ci.code replaces: free disk in the project's own workflow (spec 069)".to_string(),
        );
    }
    if !p.code_environment.is_empty() && matches!(p.code, Code::External { .. }) {
        return Err(
            "ci.code.environment applies to the managed code job, which an external ci.code replaces: check the runner in the project's own workflow (spec 159)".to_string(),
        );
    }
    if p.code_timeout_minutes.is_some() && matches!(p.code, Code::External { .. }) {
        return Err(
            "ci.code.timeout_minutes applies to the managed code job, which an external ci.code replaces: set timeout-minutes in the project's own workflow (spec 220)".to_string(),
        );
    }
    // Spec 140 section 3.1: the supply-chain workflow is its own, not the one
    // another parameter already calls.
    if let Some(workflow) = p.supply_chain.workflow() {
        let other = match &p.code {
            Code::External { workflow: code, .. } if code == workflow => Some("ci.code"),
            _ => p
                .extra_required_jobs
                .iter()
                .any(|e| e.workflow == workflow)
                .then_some("ci.extra_required_jobs"),
        };
        if let Some(other) = other {
            return Err(format!(
                "ci.supply_chain: `{workflow}` is the workflow {other} names; the supply-chain job calls a workflow of its own"
            ));
        }
    }
    if p.authored_content_text && p.authored_content.is_none() {
        return Err(
            "governance.authored_content_text needs governance.authored_content: the text is judged by the declared script".to_string(),
        );
    }
    Ok(p)
}

/// The parameters a plan uses: the declared block, plus what an upgrade from
/// before revision 4 carries forward. A revision-3 gate ran
/// `scripts/check-authored-content.sh` whenever it was executable; revision 4
/// runs only a declared script, so the upgrade declares it when it exists and
/// the check a project already ran is kept (revision 4, rule 2).
fn effective_block(
    root: &Path,
    profile: &Profile,
    manifest: &Manifest,
    block: &BTreeMap<String, serde_json::Value>,
) -> BTreeMap<String, serde_json::Value> {
    let mut block = block.clone();
    let upgrading =
        manifest.project.setup.as_ref().is_some_and(|s| {
            s.profile == profile.id && s.revision < AUTHORED_CONTENT_DECLARED_SINCE
        });
    if upgrading
        && profile.revision >= AUTHORED_CONTENT_DECLARED_SINCE
        && !block.contains_key("governance.authored_content")
        && root.join(AUTHORED_CONTENT_SCRIPT).is_file()
    {
        block.insert(
            "governance.authored_content".to_string(),
            serde_json::json!(AUTHORED_CONTENT_SCRIPT),
        );
    }
    block
}

/// What `doctor` says about the authored-content step of a recorded
/// selection (revision 4, rule 2): which script runs, or that none does.
pub fn authored_content_note(selection: &SetupSelection) -> Option<String> {
    if selection.revision < AUTHORED_CONTENT_DECLARED_SINCE {
        return None;
    }
    Some(
        match selection
            .parameters
            .get("governance.authored_content")
            .and_then(|v| v.as_str())
        {
            Some(path) => format!(
                "governance.authored_content is {path}; the gate refuses when it is absent or not executable"
            ),
            None => "governance.authored_content is not declared, so no authored-content step runs"
                .to_string(),
        },
    )
}

/// The remote's own `HEAD`, when the repository records one.
fn remote_head(root: &Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .args([
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let branch = text.strip_prefix("origin/")?.to_string();
    safe_path_chars(&branch).then_some(branch)
}

/// The parameter marker: `{{sc:name}}`. Distinct from a GitHub expression
/// (`${{ ... }}`), which is template text and passes through untouched.
const MARK: &str = "{{sc:";

/// Render one template. Every `{{sc:name}}` must be a known parameter; an
/// unknown or unterminated one is a defect in the template and is reported,
/// never written.
fn render(body: &str, values: &BTreeMap<&str, String>) -> Result<String, String> {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(start) = rest.find(MARK) {
        out.push_str(&rest[..start]);
        let after = &rest[start + MARK.len()..];
        let end = after
            .find("}}")
            .ok_or_else(|| "an unterminated {{sc: in a template".to_string())?;
        let name = &after[..end];
        let value = values
            .get(name)
            .ok_or_else(|| format!("a template names an unknown parameter `{name}`"))?;
        out.push_str(value);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// What the plan does with one path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "action")]
pub enum Action {
    /// Absent: written.
    Write,
    /// Managed and unchanged since it was written: replaced by the new bytes.
    Replace,
    /// Already the intended bytes: recorded only.
    Unchanged,
    /// Written by an interrupted apply of this plan: recorded only.
    Resumed,
    /// Not written, and named.
    Conflict {
        /// Which kind.
        kind: ConflictKind,
    },
    /// Not rendered, by the profile's own rule.
    LeftAlone {
        /// Why, and what an operator may do instead.
        note: String,
    },
    /// Not written because a prerequisite is unmet.
    Withheld,
}

impl Action {
    /// Whether the apply writes the file.
    pub fn writes(&self) -> bool {
        matches!(self, Action::Write | Action::Replace)
    }

    /// Whether the path ends up recorded as the profile's.
    pub fn records(&self) -> bool {
        matches!(
            self,
            Action::Write | Action::Replace | Action::Unchanged | Action::Resumed
        )
    }

    /// A one-word rendering.
    pub fn word(&self) -> String {
        match self {
            Action::Write => "write".into(),
            Action::Replace => "replace".into(),
            Action::Unchanged => "unchanged".into(),
            Action::Resumed => "resumed".into(),
            Action::Conflict { kind } => format!("conflict ({})", kind.word()),
            Action::LeftAlone { .. } => "left-alone".into(),
            Action::Withheld => "withheld".into(),
        }
    }
}

/// Why a path is a conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictKind {
    /// It exists and the manifest does not record it: authored, and neither
    /// adopted nor replaced.
    ExistingAuthored,
    /// Managed, and edited since it was written: kept, with the intended bytes
    /// left beside it.
    Customized,
    /// Recorded by another source.
    ForeignManaged,
    /// Written by an interrupted apply, then edited before the re-run.
    EditedAfterInterruption,
}

impl ConflictKind {
    /// A one-word rendering.
    pub fn word(self) -> &'static str {
        match self {
            ConflictKind::ExistingAuthored => "existing-authored",
            ConflictKind::Customized => "customized",
            ConflictKind::ForeignManaged => "foreign-managed",
            ConflictKind::EditedAfterInterruption => "edited-after-interruption",
        }
    }
}

/// One path of the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePlan {
    /// Repository-relative.
    pub path: String,
    /// Its role.
    pub role: Role,
    /// Whether it is a member of the target's authority set (spec 001 section
    /// 3.5): its check suite and what judges it. Applying it is the
    /// operator's act.
    pub authority_set: bool,
    /// What the plan does.
    #[serde(flatten)]
    pub action: Action,
    /// The intended bytes' digest.
    pub intended: String,
    /// The disk's digest, or `absent`.
    pub current: String,
    /// The manifest's digest, when the profile recorded the path before.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
    /// Where the intended bytes are left for a customized file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intended_copy: Option<String>,
    #[serde(skip)]
    bytes: Vec<u8>,
}

/// One prerequisite, with its observed state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prerequisite {
    /// What.
    pub name: String,
    /// What was observed.
    pub observed: String,
    /// Whether it is met.
    pub met: bool,
    /// Who owns it (spec 018 section 3.4): the target project, or the
    /// governance producer for a `spec-spine.toml` it scaffolds.
    pub owner: String,
    /// What follows when it is unmet, and what this product will not do
    /// about it; `none` when it is met.
    pub consequence: String,
}

/// How one of the six results stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResultState {
    /// Verified and satisfied.
    Satisfied,
    /// Verified and not satisfied.
    NotSatisfied,
    /// Not asked for.
    NotRun,
    /// Not verified: nothing here can say.
    Unverified,
    /// The profile was withheld.
    Withheld,
}

impl ResultState {
    /// A one-word rendering.
    pub fn word(self) -> &'static str {
        match self {
            ResultState::Satisfied => "satisfied",
            ResultState::NotSatisfied => "not-satisfied",
            ResultState::NotRun => "not-run",
            ResultState::Unverified => "unverified",
            ResultState::Withheld => "withheld",
        }
    }
}

/// One result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome {
    /// How it stands.
    pub state: ResultState,
    /// Why, for a person.
    pub detail: String,
}

impl Outcome {
    fn new(state: ResultState, detail: impl Into<String>) -> Self {
        Self {
            state,
            detail: detail.into(),
        }
    }
}

/// The six results, reported separately. A setup is complete only when all
/// six are satisfied; local initialization can be complete while the remote
/// four are unverified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Results {
    /// Every rendered path present with its intended digest, or named.
    pub files_installed: Outcome,
    /// `gate.sh governance` and `gate.sh code` ran here and passed.
    pub local_checks: Outcome,
    /// The credential exists by name, Actions enabled, token read-only.
    pub remote_prerequisites: Outcome,
    /// Branch protection requires `ci-gate` and code-owner review.
    pub required_checks: Outcome,
    /// A `ci-gate` run exists for the recorded head.
    pub ci_executed: Outcome,
    /// An evidence record exists for that head.
    pub ai_review_produced: Outcome,
}

impl Results {
    /// Whether all six are satisfied.
    pub fn complete(&self) -> bool {
        [
            &self.files_installed,
            &self.local_checks,
            &self.remote_prerequisites,
            &self.required_checks,
            &self.ci_executed,
            &self.ai_review_produced,
        ]
        .iter()
        .all(|o| o.state == ResultState::Satisfied)
    }

    fn local(files: Outcome, local_checks: Outcome) -> Self {
        let unverified = || {
            Outcome::new(
                ResultState::Unverified,
                "local initialization performs no remote read; ask with `doctor --remote`",
            )
        };
        Results {
            files_installed: files,
            local_checks,
            remote_prerequisites: unverified(),
            required_checks: unverified(),
            ci_executed: unverified(),
            ai_review_produced: unverified(),
        }
    }
}

/// The profile plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// The profile id.
    pub profile: String,
    /// Its revision.
    pub revision: u32,
    /// Its content identity.
    pub identity: String,
    /// The plan identity: approve it with `--plan <identity>`.
    pub plan_identity: String,
    /// The validated parameters.
    pub parameters: Parameters,
    /// The setup input, or its absence (spec 018 section 3.2).
    pub input: crate::setup_input::InputReport,
    /// Every effective parameter, defaults included, with where it came
    /// from (spec 018 section 3.2). Retained while the profile is withheld.
    pub effective: Vec<crate::setup_input::Effective>,
    /// Every path, in render order, the policy document last.
    pub files: Vec<FilePlan>,
    /// Local prerequisites, observed.
    pub prerequisites: Vec<Prerequisite>,
    /// Set when a prerequisite is unmet and nothing of the profile is written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub withheld: Option<String>,
    /// The command selections.
    pub commands: serde_json::Value,
    /// The reviewer's credential, by name only.
    pub credential: String,
    /// How the operator sets it.
    pub credential_command: String,
    /// What the product states and never performs.
    pub remote: Vec<String>,
    /// The runner recovered from hand-edited managed workflows and recorded
    /// as `ci.runner`, as a `runs-on` carries it (spec 086 section 3.4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovered_runner: Option<String>,
    /// The derived directory the target declares, when a `review.exclude`
    /// that is recorded or supplied does not cover it (spec 088 section 3.4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uncovered_derived: Option<String>,
    /// The note of spec 140 section 5: `ci.supply_chain` is `cargo` and the
    /// target has no `Cargo.toml` at its root. Reported, and nothing else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supply_chain_note: Option<String>,
    /// A newer revision this binary renders, when the plan renders an older
    /// one: the plan keeps the declared revision and never renders this one
    /// (spec 143 section 3.1); `env upgrade` is the step to it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer_renderable: Option<u32>,
    /// The ignore patterns the profile adds.
    pub ignore_fragment: String,
    /// The six results.
    pub results: Results,
    /// The declaration's `setup` block as the apply records it.
    #[serde(skip)]
    pub selection: Option<SetupSelection>,
    #[serde(skip)]
    before: BTreeMap<String, String>,
}

impl Plan {
    /// Paths named as conflicts.
    pub fn conflicts(&self) -> Vec<&FilePlan> {
        self.files
            .iter()
            .filter(|f| matches!(f.action, Action::Conflict { .. }))
            .collect()
    }

    /// Whether the profile is fully applied by this plan: not withheld and
    /// no conflict.
    pub fn whole(&self) -> bool {
        self.withheld.is_none() && self.conflicts().is_empty()
    }

    /// Why it is not whole, for a step report.
    pub fn shortfall(&self) -> Option<String> {
        if let Some(why) = &self.withheld {
            return Some(format!("setup profile {} withheld: {why}", self.profile));
        }
        let conflicts: Vec<String> = self
            .conflicts()
            .iter()
            .map(|f| format!("{} ({})", f.path, f.action.word()))
            .collect();
        (!conflicts.is_empty()).then(|| {
            format!(
                "setup profile {}: {} conflict(s): {}",
                self.profile,
                conflicts.len(),
                conflicts.join(", ")
            )
        })
    }

    /// A human-readable rendering.
    pub fn render(&self) -> String {
        let mut out = format!(
            "setup      {} revision {} (identity {}), plan {}\n",
            self.profile,
            self.revision,
            &self.identity[..12],
            self.plan_identity
        );
        if let Some(newer) = self.newer_renderable {
            out.push_str(&format!(
                "setup      revision {newer} is renderable by this binary and is not rendered here: env upgrade moves to it\n"
            ));
        }
        match (&self.input.supplied, &self.input.digest) {
            (true, Some(digest)) => out.push_str(&format!(
                "setup      input {} ({}, digest {})\n",
                self.input.path.as_deref().unwrap_or(""),
                crate::setup_input::SCHEMA,
                short(digest)
            )),
            _ => out.push_str(&format!("setup      input none: {}\n", self.input.detail)),
        }
        for e in &self.effective {
            out.push_str(&format!(
                "setup      parameter {} = {} ({})\n",
                e.name,
                e.value,
                e.provenance.word()
            ));
        }
        for p in &self.prerequisites {
            out.push_str(&format!(
                "setup      prerequisite {}: {} ({}; owner {})\n",
                p.name,
                if p.met { "met" } else { "UNMET" },
                p.observed,
                p.owner
            ));
            if !p.met {
                // One line each: spec 141's remedy shows the line to add.
                for line in p.consequence.lines() {
                    out.push_str(&format!("             {line}\n"));
                }
            }
        }
        // Spec 167 section 3.5: stated before adoption, from no remote read.
        out.push_str(GUARD_BLOCK);
        if let Some(why) = &self.withheld {
            out.push_str(&format!("setup      withheld: {why}\n"));
        }
        if let Some(runner) = &self.recovered_runner {
            out.push_str(&format!(
                "setup      runner recovered from the managed workflows: ci.runner = {runner}, recorded and rendered (spec 086)\n"
            ));
        }
        if let Some(dir) = &self.uncovered_derived {
            out.push_str(&format!(
                "setup      review.exclude = {} does not cover the derived directory spec-spine.toml declares, {dir}; the value is kept, and the AI review is shown the paths under {dir} (spec 088)\n",
                serde_json::json!(self.parameters.exclude)
            ));
        }
        if let Some(note) = &self.supply_chain_note {
            out.push_str(&format!("setup      note: {note}\n"));
        }
        for f in &self.files {
            out.push_str(&format!(
                "setup      {:<11} {}{}\n",
                f.action.word(),
                f.path,
                if f.authority_set {
                    " [authority set]"
                } else {
                    ""
                }
            ));
            if let Action::LeftAlone { note } = &f.action {
                out.push_str(&format!("             {note}\n"));
            }
            if let Action::Conflict { kind } = &f.action {
                out.push_str(&format!(
                    "             {}: previous {}, current {}, intended {}{}\n",
                    kind.word(),
                    f.previous.as_deref().map_or("none", short),
                    short(&f.current),
                    short(&f.intended),
                    f.intended_copy
                        .as_ref()
                        .map(|p| format!("; intended bytes at {p}"))
                        .unwrap_or_default()
                ));
            }
        }
        out.push_str(&format!(
            "setup      authored content: {}\n",
            match &self.parameters.authored_content {
                Some(path) => format!(
                    "{path} (governance.authored_content; absent or not executable refuses)"
                ),
                None =>
                    "none declared (governance.authored_content), so no authored-content step runs"
                        .to_string(),
            }
        ));
        out.push_str(&format!(
            "setup      credential {} (by name only; set it with `{}`)\n",
            self.credential, self.credential_command
        ));
        for r in &self.remote {
            out.push_str(&format!("setup      remote obligation: {r}\n"));
        }
        for (name, o) in results_rows(&self.results) {
            out.push_str(&format!(
                "result     {name:<22} {} ({})\n",
                o.state.word(),
                o.detail
            ));
        }
        out
    }
}

fn short(s: &str) -> &str {
    if s.len() == 64 { &s[..12] } else { s }
}

/// The six results as named rows.
pub fn results_rows(r: &Results) -> [(&'static str, &Outcome); 6] {
    [
        ("files-installed", &r.files_installed),
        ("local-checks", &r.local_checks),
        ("remote-prerequisites", &r.remote_prerequisites),
        ("required-checks", &r.required_checks),
        ("ci-executed", &r.ci_executed),
        ("ai-review-produced", &r.ai_review_produced),
    ]
}

/// The resume record: written before the first write, removed after the
/// manifest is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resume {
    /// Schema version.
    pub version: u32,
    /// The plan identity that started it.
    pub plan_identity: String,
    /// Each path it would write, in order, with its state before (a digest,
    /// or `absent`).
    pub paths: Vec<ResumePath>,
}

/// One path of the resume record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumePath {
    /// Repository-relative.
    pub path: String,
    /// Its state before the interrupted apply.
    pub before: String,
}

impl Resume {
    /// Read the record, if one is there.
    pub fn read(root: &Path) -> Option<Resume> {
        let bytes = std::fs::read(root.join(RESUME_PATH)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

fn observe(path: &Path) -> String {
    match std::fs::read(path) {
        Ok(bytes) => digest_bytes(&bytes),
        Err(_) => "absent".to_string(),
    }
}

/// The exact pin a `spec-spine.toml` states, when it states one: an
/// uncommented `required_version = "=X.Y.Z"` in `[meta]`, read the way the
/// rendered `install-spec-spine.sh` reads it.
pub fn exact_pin(text: &str) -> Result<String, String> {
    let value = statecraft_environment::spine_pin::value(text)?;
    statecraft_environment::spine_pin::exact(&value.requirement)
        .map(str::to_string)
        .map_err(|reason| {
            format!(
                "required_version {:?} is not an exact pin: {reason}",
                value.requirement
            )
        })
}

/// Everything the plan reads, supplied by the flow.
pub struct Inputs<'a> {
    /// The project.
    pub root: &'a Path,
    /// The profile.
    pub profile: &'a Profile,
    /// The declaration's parameters.
    pub block: &'a BTreeMap<String, serde_json::Value>,
    /// The manifest as the flow holds it.
    pub manifest: &'a Manifest,
    /// The bytes `spec-spine.toml` will have after the governance step: the
    /// disk's when the file exists, else the producer's. The default of
    /// `review.exclude` is the derived directory they declare (spec 088
    /// section 3.4).
    pub spec_spine_toml: Option<&'a str>,
    /// What spec 018 binds beyond the profile's own reads: the setup input,
    /// the parameters it named, and the linked producer.
    pub bound: &'a crate::setup_input::Bound,
}

/// The paths code-owner review must cover: every rendered file but
/// CODEOWNERS itself, the policy, the desired-state document, an external
/// code selection's workflow and script, and an external supply-chain
/// selection's workflow (spec 140).
fn owned_paths(profile: &Profile, params: &Parameters) -> Vec<String> {
    let mut owned: Vec<String> = profile
        .templates
        .iter()
        .filter(|t| t.role != Role::Codeowners)
        .map(|t| t.path.clone())
        .chain([
            POLICY_PATH.to_string(),
            crate::remote_state::PATH.to_string(),
        ])
        .collect();
    if let Code::External { workflow, script } = &params.code {
        owned.extend([workflow.clone(), script.clone()]);
    }
    if let Some(workflow) = params.supply_chain.workflow() {
        owned.push(workflow.to_string());
    }
    owned.extend(params.bump_labels.clone());
    owned
}

/// The value of every template parameter for `revision` and `identity` under
/// `params`. The plan renders the profile's own; spec 086 section 3.4 also
/// renders what a recorded selection rendered.
fn template_values(
    profile: &Profile,
    revision: u32,
    identity: &str,
    params: &Parameters,
) -> BTreeMap<&'static str, String> {
    let mut values: BTreeMap<&'static str, String> = BTreeMap::new();
    values.insert("profile.revision", revision.to_string());
    values.insert("profile.identity", identity.to_string());
    values.insert("default_branch", params.default_branch.clone());
    values.insert("review.diff_cap", params.diff_cap.to_string());
    values.insert("review.context_tokens", params.context_tokens.to_string());
    values.insert("review.max_calls", params.max_calls.to_string());
    values.insert("review.deletion_cap", params.deletion_cap.to_string());
    values.insert("review.exclude", params.exclude.join(" "));
    values.insert(
        "release.branch_pattern",
        params.release_branch_pattern.clone(),
    );
    values.insert("review.tool_version", REVIEW_TOOL_VERSION.to_string());
    values.insert(
        "review.default_context_paths",
        DEFAULT_CONTEXT_PATHS.join(" "),
    );
    for (name, on) in [
        ("governance.enforce_coverage", params.enforce_coverage),
        (
            "governance.authored_content_text",
            params.authored_content_text,
        ),
        ("governance.gate_each_commit", params.gate_each_commit),
        (
            "governance.require_signed_commits",
            params.require_signed_commits,
        ),
        (
            "governance.require_default_base",
            params.require_default_base,
        ),
        ("governance.fail_on_unresolved", params.fail_on_unresolved),
        ("governance.require_ratified", params.require_ratified),
    ] {
        values.insert(name, on.to_string());
    }
    values.insert(
        "governance.authored_content",
        params.authored_content.clone().unwrap_or_default(),
    );
    values.insert(
        "ci.code_script",
        match &params.code {
            Code::Rust => String::new(),
            Code::External { script, .. } => script.clone(),
        },
    );
    // Revision 24 (spec 067): what a post-merge push renders, or nothing.
    let post_merge = post_merge_at(revision, params);
    for (name, line) in [
        (
            "ci.post_merge.skip",
            "    if: github.event_name != 'push'\n",
        ),
        ("ci.post_merge.after_preflight", AFTER_PREFLIGHT_IF),
        (
            "ci.post_merge.lookup",
            "          lookup-only: ${{ github.event_name == 'push' }}\n",
        ),
        (
            "ci.post_merge.fill",
            "        if: github.event_name != 'push' || steps.cargo-cache.outputs.cache-hit != 'true'\n",
        ),
    ] {
        values.insert(name, if post_merge { line } else { "" }.to_string());
    }
    // Revision 25 (spec 069): the free-disk step, or nothing. On a post-merge
    // push it carries the build's condition, so a key that hit removes nothing.
    values.insert(
        "ci.code.free_disk",
        if params.free_disk {
            free_disk_step(post_merge)
        } else {
            String::new()
        },
    );
    // Revision 46 (spec 159): the runner environment step and its
    // failure-only repeat, or nothing.
    let (before, after) = environment_steps(&params.code_environment);
    values.insert("ci.code.environment", before);
    values.insert("ci.code.environment_after", after);
    // Revision 56 (spec 220): the code job's time limit.
    let minutes = params.code_timeout_minutes.unwrap_or(CODE_TIMEOUT_MINUTES);
    values.insert("ci.code.timeout_minutes", minutes.to_string());
    // Revision 50 (spec 172): the act verifier's step and the gate's use of
    // it, or nothing: a project that declares no governance.cell_acts is
    // rendered as spec 169 alone renders it.
    for (name, text) in [
        (
            "cell_acts.functions",
            include_str!("../profiles/github-actions-rust/scripts/ci-gate-cell-acts.sh"),
        ),
        ("cell_acts.pull_request", CELL_ACTS_PULL_REQUEST),
        ("cell_acts.merge_group", CELL_ACTS_MERGE_GROUP),
        (
            "cell_acts.verifier",
            include_str!("../profiles/github-actions-rust/workflows/cell-acts-verifier.yml"),
        ),
    ] {
        let declared = params.cell_acts.is_some();
        values.insert(name, if declared { text } else { "" }.to_string());
    }
    // Revision 51 (spec 196): the comparison's step and where it says what it
    // wrote, or nothing.
    let (step, env) = match params.bump_labels {
        Some(_) => (
            include_str!("../profiles/github-actions-rust/workflows/bump-labels.yml"),
            "          BUMP_LABELS: ${{ steps.bump.outputs.record }}\n",
        ),
        None => ("", ""),
    };
    values.insert("review.bump_step", step.to_string());
    values.insert("review.bump_env", env.to_string());
    // Revision 30 (spec 076): the one download function, in each step that
    // downloads a pinned archive.
    values.insert("ci.fetch", PINNED_FETCH.to_string());
    // Revision 35 (spec 110): the machine each downloading step installs for.
    values.insert("ci.arch", RUNNER_ARCH.to_string());
    // Revision 33 (spec 086): the one value every runs-on carries.
    values.insert("ci.runner", params.runner.rendered());
    let (extra_jobs, extra_needs) = extra_job_text(&params.extra_required_jobs, post_merge);
    values.insert("ci.extra_jobs", extra_jobs);
    values.insert("ci.extra_needs", extra_needs);
    values.insert(
        "codeowners.lines",
        owned_paths(profile, params)
            .iter()
            .map(|p| format!("/{p} {}", params.code_owners.join(" ")))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    values
}

/// One template's text under `values`, with an external code selection's
/// call in place of the managed code job.
fn rendered(
    t: &Template,
    values: &BTreeMap<&'static str, String>,
    params: &Parameters,
    post_merge: bool,
) -> Result<String, String> {
    let mut text = render(&t.body, values)?;
    if t.path == ".github/workflows/statecraft-ci.yml"
        && let Code::External { workflow, .. } = &params.code
    {
        let start = text
            .find("  code:\n")
            .ok_or("code job absent from profile")?;
        // The code job ends where revision 22's supply-chain job and its
        // comment begin (spec 044).
        let end = text[start..]
            .find(SUPPLY_CHAIN_MARK)
            .ok_or("supply-chain absent from profile")?
            + start;
        text.replace_range(start..end, &format!("  code:\n    name: code\n    needs: [preflight]\n{}{}    uses: ./{workflow} # zizmor: ignore[self-repository]\n{}    permissions:\n      contents: read\n\n", if post_merge { AFTER_PREFLIGHT_IF } else { "" }, job_concurrency("code"), if post_merge { post_merge_with() } else { String::new() }));
    }
    if t.path == ".github/workflows/statecraft-ci.yml" && params.supply_chain != SupplyChain::Cargo
    {
        // Spec 140 sections 3.3 and 3.4: under `external` and `none` the
        // required job keeps its id and name and loses revision 22's body.
        // Under `cargo` nothing here runs, so that job is revision 39's.
        let start = text
            .find(SUPPLY_CHAIN_MARK)
            .ok_or("supply-chain absent from profile")?;
        let end = text[start..]
            .find(WORKFLOW_LINT_MARK)
            .ok_or("workflow-lint absent from profile")?
            + start;
        let job = match &params.supply_chain {
            SupplyChain::External { workflow } => supply_chain_call(workflow, post_merge),
            _ => supply_chain_off(&text[start..end])?,
        };
        text.replace_range(start..end, &job);
    }
    Ok(text)
}

/// Spec 140 section 3.3: the required supply-chain job as a call of the
/// project's workflow, with `contents: read`, no inherited secret and the
/// job concurrency of spec 059. Under a post-merge push it carries the
/// condition and the `post_merge` input an external code call carries (spec
/// 067); that condition reads `needs.preflight.result`, so the call needs
/// preflight there, as an external code call does.
fn supply_chain_call(workflow: &str, post_merge: bool) -> String {
    let (after_preflight, with) = if post_merge {
        (
            format!("    needs: [preflight]\n{AFTER_PREFLIGHT_IF}"),
            post_merge_with(),
        )
    } else {
        (String::new(), String::new())
    };
    format!(
        "  # Revision {SUPPLY_CHAIN_SELECTION_SINCE} (spec 140 section 3.3): ci.supply_chain is external. The required\n  # job is a call of the project's own workflow, which judges its own\n  # ecosystem's dependencies; a skipped or cancelled call blocks ci-gate.\n  supply-chain:\n    name: supply-chain\n{after_preflight}{}    uses: ./{workflow} # zizmor: ignore[self-repository]\n{with}    permissions:\n      contents: read\n\n",
        job_concurrency("supply-chain")
    )
}

/// Spec 140 section 3.4: the supply-chain job under `none`, from the cargo
/// job as rendered (`cargo`, from its comment to the next job's): its id,
/// name, post-merge condition, concurrency and runner are kept as they are,
/// and its steps become the one step that says the check is off. It checks
/// out nothing and installs nothing.
fn supply_chain_off(cargo: &str) -> Result<String, String> {
    let from = cargo
        .find("  supply-chain:\n")
        .ok_or("supply-chain job absent from profile")?;
    let steps = cargo[from..]
        .find("    steps:\n")
        .ok_or("supply-chain steps absent from profile")?
        + from;
    Ok(format!(
        "  # Revision {SUPPLY_CHAIN_SELECTION_SINCE} (spec 140 section 3.4): ci.supply_chain is none. The required job\n  # stays and passes: it checks out nothing, installs nothing and says that\n  # no dependency check runs. ci-gate says the same in its summary.\n{}    steps:\n      - name: supply-chain is off\n        run: |\n          echo \"- {SUPPLY_CHAIN_OFF}\" >> \"$GITHUB_STEP_SUMMARY\"\n          echo \"{SUPPLY_CHAIN_OFF}\"\n\n",
        &cargo[from..steps]
    ))
}

/// The CI workflow template of revisions 33 and 34, which revision 35 changed
/// (spec 110), retained so that a recovery (spec 086 section 3.4) can still
/// reproduce what a project recorded at revision 32, 33 or 34 was rendered.
pub const CI_WORKFLOW_BEFORE_ARCH: &str =
    include_str!("../profiles/retained/github-actions-rust-r34-statecraft-ci.yml");

/// `t` as `revision` held it: the retained CI workflow before revision 35,
/// and `t` itself otherwise.
fn held_template(t: &Template, revision: u32) -> std::borrow::Cow<'_, Template> {
    if revision < RUNNER_ARCH_SINCE && t.path == ".github/workflows/statecraft-ci.yml" {
        std::borrow::Cow::Owned(Template {
            body: CI_WORKFLOW_BEFORE_ARCH.to_string(),
            ..t.clone()
        })
    } else {
        std::borrow::Cow::Borrowed(t)
    }
}

/// A hand-edited runner, recovered (spec 086 section 3.4). `Some` when every
/// managed workflow is the profile's, at least one no longer has its recorded
/// bytes, each differs from what the recorded selection rendered only in
/// job-level `runs-on` values and comment lines, and all of them name one
/// runner that reads under section 3.1 and that a declared `ci.runner` does
/// not contradict. Reads the project's own files and the recorded
/// selection's rendering, nothing else.
fn recovered_runner(
    inputs: &Inputs<'_>,
    declared: Option<&Runner>,
    intended: &BTreeMap<&'static str, String>,
    params: &Parameters,
) -> Option<Runner> {
    let (root, profile) = (inputs.root, inputs.profile);
    let selection = inputs
        .manifest
        .project
        .setup
        .as_ref()
        .filter(|s| s.profile == profile.id)?;
    // What the recorded selection rendered, from the templates held here. It
    // is used only where it reproduces the recorded digest: revision 32's
    // workflows are these templates with the default runner (section 3.2).
    let recorded = default_exclusion(
        selection.revision,
        inputs.spec_spine_toml,
        &selection.parameters,
    )
    .and_then(|dir| parameters(root, &selection.parameters, &dir))
    .ok();
    let values = recorded
        .as_ref()
        .map(|p| template_values(profile, selection.revision, &selection.identity, p));
    let recorded_runner = recorded
        .as_ref()
        .map_or_else(|| DEFAULT_RUNNER.to_string(), |p| p.runner.rendered());
    let mut edited = false;
    let mut found: Option<Runner> = None;
    for t in profile
        .templates
        .iter()
        .filter(|t| t.role == Role::Workflow)
    {
        let was = inputs
            .manifest
            .entry(&t.path)
            .filter(|e| e.class == Class::Managed && e.source.identity.starts_with(SOURCE_PREFIX))
            .map(|e| e.digest.as_str())?;
        let current = std::fs::read_to_string(root.join(&t.path)).ok()?;
        let runner = written_runner(&current)?;
        if found.as_ref().is_some_and(|f| *f != runner) {
            return None;
        }
        found = Some(runner.clone());
        if digest_bytes(current.as_bytes()) == was {
            continue;
        }
        edited = true;
        // Already what this plan renders with that runner: an interrupted
        // apply of the recovery wrote it.
        let mut with = intended.clone();
        with.insert("ci.runner", runner.rendered());
        if rendered(t, &with, params, post_merge_at(profile.revision, params))
            .is_ok_and(|text| text == current)
        {
            continue;
        }
        // Only the runs-on values moved: the recorded bytes are the file
        // with the recorded runner written back, whatever revision wrote it.
        if digest_bytes(with_runner(&current, &recorded_runner).as_bytes()) == was {
            continue;
        }
        // Comment lines moved as well: compare with the recorded rendering,
        // which needs its bytes, from the template the recorded revision held.
        let held = held_template(t, selection.revision);
        let reproduced = recorded.as_ref().zip(values.as_ref()).and_then(|(p, v)| {
            rendered(&held, v, p, post_merge_at(selection.revision, p))
                .ok()
                .filter(|text| digest_bytes(text.as_bytes()) == was)
        })?;
        if without_runner_and_comments(&current) != without_runner_and_comments(&reproduced) {
            return None;
        }
    }
    let found = found.filter(|_| edited)?;
    declared.is_none_or(|d| *d == found).then_some(found)
}

/// Compute the profile plan. Reads, never writes. `Err` is a refusal: a
/// parameter the profile does not accept, or a template defect.
pub fn plan(inputs: &Inputs<'_>) -> Result<Plan, String> {
    let root = inputs.root;
    let profile = inputs.profile;
    let mut block = effective_block(root, profile, inputs.manifest, inputs.block);
    let default_exclude = default_exclusion(profile.revision, inputs.spec_spine_toml, &block)?;
    let mut params = parameters(root, &block, &default_exclude)?;
    let uncovered_derived = uncovered_derived(profile.revision, inputs.spec_spine_toml, &params);
    if post_merge_push(profile, &params) {
        let called = params
            .extra_required_jobs
            .iter()
            .map(|e| ("ci.extra_required_jobs", e.workflow.as_str()))
            .chain(match &params.code {
                Code::External { workflow, .. } => Some(("ci.code.workflow", workflow.as_str())),
                Code::Rust => None,
            })
            // Spec 140 section 3.1: an external supply-chain call is passed
            // the input as an external code call is.
            .chain(
                params
                    .supply_chain
                    .workflow()
                    .map(|workflow| ("ci.supply_chain.workflow", workflow)),
            );
        for (key, workflow) in called {
            if !declares_post_merge(root, workflow) {
                return Err(format!(
                    "{key}: `{workflow}` must declare the boolean workflow_call input `{POST_MERGE_INPUT}` (on: workflow_call: inputs: {POST_MERGE_INPUT}: type: boolean), because revision {POST_MERGE_SINCE} passes it where the merge queue is required (spec 067)"
                ));
            }
        }
    }
    let identity = profile.identity();
    let source = profile.source_identity();

    // Prerequisites, observed (S-4: the exact pin is required; spec 018
    // section 3.4: each with its owner and consequence).
    let mut prerequisites = crate::prerequisite::observe(
        root,
        &crate::prerequisite::Pin {
            text: inputs.spec_spine_toml,
            adopted: std::fs::symlink_metadata(root.join("spec-spine.toml")).is_ok(),
            producer_version: &inputs.bound.producer_version,
        },
        &params,
    );
    // Spec 044 section 3.2, O-1: the supply-chain job judges against a
    // committed deny.toml, so a revision that runs it is withheld without one.
    // Spec 140 section 3.2: only under `cargo`. Under `external` and `none`
    // deny.toml is not observed: an absent one withholds nothing and a
    // present one is not read.
    if profile.revision >= SUPPLY_CHAIN_SINCE && params.supply_chain == SupplyChain::Cargo {
        prerequisites.push(crate::prerequisite::dependency_policy(root));
    }
    // Spec 144 section 3.1: each request document is the project's, and a
    // prerequisite as deny.toml is.
    for check in &params.extra_checks {
        prerequisites.push(crate::prerequisite::extra_check_request(
            root,
            &check.request,
        ));
    }
    // Spec 144 section 3.1, R-2: a pin too old for a verb fails here and not
    // in CI. The selected spec-spine is the release the exact pin names,
    // which is the linked producer's or the plan is withheld above; so the
    // capabilities asked are the linked producer's own, unless the flow
    // bound another document.
    if !params.extra_checks.is_empty() {
        let listed = match &inputs.bound.spine_verbs {
            Some(verbs) => verbs.clone(),
            None => producer_verbs()?,
        };
        for check in &params.extra_checks {
            if !listed.contains(&check.verb) {
                return Err(format!(
                    "governance.extra_checks: spec-spine {} does not list the verb `{}` in its capabilities document; pin a release that has it, or remove the entry",
                    inputs.bound.producer_version, check.verb
                ));
            }
        }
    }
    // Spec 141 section 3.2: from revision 41 a pinned owner signer is a
    // prerequisite, observed from the effective parameters and never from
    // the candidate's policy.
    if profile.revision >= OWNER_SIGNERS_REQUIRED_SINCE {
        prerequisites.push(crate::prerequisite::owner_signers(&params));
    }
    // Spec 140 section 5 (the owner's decision of 2026-12-10): a note and
    // nothing else. It is the only read of Cargo.toml here; it neither
    // withholds the profile nor selects a kind, and the plan identity does
    // not carry it.
    let supply_chain_note = (params.supply_chain == SupplyChain::Cargo
        && std::fs::symlink_metadata(root.join("Cargo.toml")).is_err())
    .then(|| SUPPLY_CHAIN_CARGO_NOTE.to_string());
    let unmet: Vec<String> = prerequisites
        .iter()
        .filter(|p| !p.met)
        .map(|p| format!("{}: {}", p.name, p.observed))
        .collect();
    let withheld =
        (!unmet.is_empty()).then(|| format!("unmet prerequisite(s): {}", unmet.join("; ")));

    let mut values = template_values(profile, profile.revision, &identity, &params);
    let post_merge = post_merge_push(profile, &params);
    let owned_paths = owned_paths(profile, &params);

    // Revision 33 (spec 086 section 3.4): a runner edited into the managed
    // workflows by hand is recorded as ci.runner and rendered, once.
    let recovered = withheld
        .is_none()
        .then(|| {
            let declared = block.contains_key("ci.runner").then_some(&params.runner);
            recovered_runner(inputs, declared, &values, &params)
        })
        .flatten();
    if let Some(runner) = &recovered {
        block.insert(
            "ci.runner".to_string(),
            serde_json::to_value(runner).expect("serializable"),
        );
        values.insert("ci.runner", runner.rendered());
        params.runner = runner.clone();
    }

    let resume = Resume::read(root);
    let recorded = |rel: &str| {
        resume
            .as_ref()
            .and_then(|r| r.paths.iter().find(|p| p.path == rel))
            .map(|p| p.before.clone())
    };

    let mut files = Vec::new();
    let mut before = BTreeMap::new();
    let workflows: Vec<&str> = profile
        .templates
        .iter()
        .filter(|t| t.role == Role::Workflow)
        .map(|t| t.path.as_str())
        .collect();
    let classify = |rel: &str, bytes: &[u8]| -> (Action, String, Option<String>) {
        let intended = digest_bytes(bytes);
        let current = observe(&root.join(rel));
        let entry = inputs.manifest.entry(rel);
        let previous = entry
            .filter(|e| e.class == Class::Managed && e.source.identity.starts_with(SOURCE_PREFIX))
            .map(|e| e.digest.clone());
        let action = if withheld.is_some() {
            Action::Withheld
        } else if let Some(prev) = &previous {
            if current == intended {
                Action::Unchanged
            } else if current == *prev
                || current == "absent"
                || (recovered.is_some() && workflows.contains(&rel))
            {
                Action::Replace
            } else {
                Action::Conflict {
                    kind: ConflictKind::Customized,
                }
            }
        } else if entry.is_some() {
            Action::Conflict {
                kind: ConflictKind::ForeignManaged,
            }
        } else if current == "absent" {
            Action::Write
        } else if let Some(was) = recorded(rel) {
            if current == intended {
                Action::Resumed
            } else if current == was {
                Action::Replace
            } else {
                Action::Conflict {
                    kind: ConflictKind::EditedAfterInterruption,
                }
            }
        } else {
            // Authored, even when its bytes happen to equal the intended ones:
            // adopting it would claim the operator's CI is the profile's.
            Action::Conflict {
                kind: ConflictKind::ExistingAuthored,
            }
        };
        (action, current, previous)
    };

    for t in &profile.templates {
        let text = rendered(t, &values, &params, post_merge)?;
        let bytes = text.into_bytes();
        let managed_before = inputs
            .manifest
            .entry(&t.path)
            .is_some_and(|e| e.source.identity.starts_with(SOURCE_PREFIX));
        let (mut action, current, previous) = classify(&t.path, &bytes);
        let mut path = t.path.clone();
        if t.only_when_absent && !managed_before {
            match t.role {
                Role::Makefile if current != "absent" => {
                    action = Action::LeftAlone {
                        note: "a Makefile exists and is yours; it is never edited. To run the same gate, add: `gate: ; sh scripts/statecraft/gate.sh governance` and `code: ; sh scripts/statecraft/gate.sh code`".into(),
                    };
                }
                Role::Codeowners => {
                    let existing = CODEOWNERS_LOCATIONS.iter().find(|p| root.join(p).exists());
                    if let Some(found) = existing {
                        path = (*found).to_string();
                        action = Action::LeftAlone {
                            note: format!(
                                "{found} exists and is yours; make it name owners for the profile's files so code-owner review covers them (S-3)"
                            ),
                        };
                    } else if params.code_owners.is_empty() {
                        action = Action::LeftAlone {
                            note: "no review.code_owners declared, so no CODEOWNERS is rendered; code-owner review of the profile's files stays a remote obligation (S-3)".into(),
                        };
                    }
                }
                _ => {}
            }
        }
        let intended = digest_bytes(&bytes);
        let intended_copy = matches!(
            action,
            Action::Conflict {
                kind: ConflictKind::Customized | ConflictKind::EditedAfterInterruption
            }
        )
        .then(|| format!("{INTENDED_DIR}/{path}.intended"));
        before.insert(path.clone(), current.clone());
        files.push(FilePlan {
            // Revision 23 (spec 056): the guide is listed in the policy's
            // files, which ci-gate.sh reads as the authority set, so it is
            // reported as a member here as well.
            authority_set: matches!(
                t.role,
                Role::Workflow | Role::Script | Role::Policy | Role::Codeowners | Role::Guide
            ),
            path,
            role: t.role,
            action,
            intended,
            current,
            previous,
            intended_copy,
            bytes,
        });
    }

    // Revision 16 (spec 012 section 3.1): the remote desired-state document,
    // rendered before the policy so the policy lists it.
    let desired = crate::remote_state::render(&crate::remote_state::Rendering {
        profile: crate::remote_state::ProfileClaim {
            id: profile.id.clone(),
            revision: profile.revision,
            identity: identity.clone(),
        },
        default_branch: &params.default_branch,
        gate_app_id: GATE_APP_ID,
        approval_app: params.approval_app.as_ref().map(|app| app.id),
        extra_jobs: params
            .extra_required_jobs
            .iter()
            .map(|e| (e.job.clone(), e.workflow.clone()))
            .collect(),
        governed_paths: owned_paths.iter().map(|p| format!("/{p}")).collect(),
        code_owners: &params.code_owners,
        exception_environment: EXCEPTION_ENVIRONMENT,
        credentials: credentials(),
        remote: &params.remote,
    });
    let desired_bytes = desired.canonical();
    {
        let rel = crate::remote_state::PATH;
        let (action, current, previous) = classify(rel, &desired_bytes);
        before.insert(rel.to_string(), current.clone());
        files.push(FilePlan {
            path: rel.to_string(),
            role: Role::RemoteState,
            authority_set: true,
            intended_copy: matches!(
                action,
                Action::Conflict {
                    kind: ConflictKind::Customized | ConflictKind::EditedAfterInterruption
                }
            )
            .then(|| format!("{INTENDED_DIR}/{rel}.intended")),
            action,
            intended: digest_bytes(&desired_bytes),
            current,
            previous,
            bytes: desired_bytes,
        });
    }

    // The policy document, rendered last because it lists the others.
    let mut policy = static_policy();
    policy["id"] = serde_json::json!(profile.id);
    policy["revision"] = serde_json::json!(profile.revision);
    policy["identity"] = serde_json::json!(identity);
    policy["parameters"] = serde_json::to_value(&params).expect("serializable");
    policy["review"]["release_branch_pattern"] = serde_json::json!(params.release_branch_pattern);
    // Revision 17 (spec 041): the review reads this selection from the
    // policy at the base, never from the candidate.
    policy["review"]["context_paths"] = serde_json::json!(params.context_paths);
    policy["review"]["default_context_paths"] = serde_json::json!(DEFAULT_CONTEXT_PATHS);
    let commands = commands_for(&params);
    policy["commands"] = commands.clone();
    if let Code::External { workflow, script } = &params.code {
        policy["prerequisites"]["local"] = serde_json::json!([
            "an exact spec-spine pin",
            workflow,
            script,
            "a git work tree"
        ]);
        policy["jobs"]["code"]["workflow"] = serde_json::json!(workflow);
    }
    // Spec 140 section 3.5: the selection is in the policy, which is in the
    // authority set, so a change of kind or of workflow is an authority
    // change the base judges. `parameters.supplyChain` carries it as well.
    policy["jobs"]["supply-chain"]["mode"] = serde_json::json!(params.supply_chain.mode());
    if let Some(workflow) = params.supply_chain.workflow() {
        policy["jobs"]["supply-chain"]["workflow"] = serde_json::json!(workflow);
        if let Some(local) = policy["prerequisites"]["local"].as_array_mut() {
            local.insert(local.len() - 1, serde_json::json!(workflow));
        }
    }
    // Revision 7: a declared extra job is required on every event, by the
    // same rule as the profile's own required jobs.
    for e in &params.extra_required_jobs {
        policy["jobs"][e.job.as_str()] = serde_json::json!({
            "required": true,
            "optional": false,
            "declared": "ci.extra_required_jobs",
            "workflow": e.workflow,
            "pull_request": "required",
            "push": "required",
            "merge_group": "required",
        });
    }
    // Revision 24 (spec 067): with a required queue, a push to the default
    // branch judges by the post-merge rule.
    if post_merge {
        let mut judged: Vec<String> = POST_MERGE_JOBS.iter().map(|j| j.to_string()).collect();
        judged.extend(params.extra_required_jobs.iter().map(|e| e.job.clone()));
        for job in judged {
            policy["jobs"][job.as_str()]["push"] = serde_json::json!("post-merge");
        }
        policy["post_merge_rule"] = serde_json::json!({
            "applies": "a push to the default branch while remote.merge_queue.required is true",
            "requires": "every post-merge job skipped or succeeded, and the pushed commit's completed merge-queue run of statecraft-ci with ci-gate success",
            "input": POST_MERGE_INPUT,
        });
    }
    policy["files"] = serde_json::json!(
        files
            .iter()
            .filter(|f| f.role != Role::Makefile && !matches!(f.action, Action::LeftAlone { .. }))
            .map(|f| serde_json::json!({"path": f.path, "digest": f.intended, "role": f.role}))
            .collect::<Vec<_>>()
    );
    let mut policy_bytes = serde_json::to_string_pretty(&policy).expect("serializable");
    policy_bytes.push('\n');
    let policy_bytes = policy_bytes.into_bytes();
    let (action, current, previous) = classify(POLICY_PATH, &policy_bytes);
    before.insert(POLICY_PATH.to_string(), current.clone());
    let intended = digest_bytes(&policy_bytes);
    files.push(FilePlan {
        path: POLICY_PATH.to_string(),
        role: Role::Policy,
        authority_set: true,
        intended_copy: matches!(
            action,
            Action::Conflict {
                kind: ConflictKind::Customized | ConflictKind::EditedAfterInterruption
            }
        )
        .then(|| format!("{INTENDED_DIR}/{POLICY_PATH}.intended")),
        action,
        intended,
        current,
        previous,
        bytes: policy_bytes,
    });

    // The plan identity: the profile, the declared block, and every path the
    // plan reads or would write, observed and intended. Spec 018 section 3.5
    // adds the input or its absence, the linked producer and its pinned
    // scaffold, and every prerequisite observation.
    let mut id_text = format!("profile {identity}\nsource {source}\n");
    id_text.push_str(&inputs.bound.input.identity_line());
    for fact in &inputs.bound.facts {
        id_text.push_str(&format!("{fact}\n"));
    }
    for p in &prerequisites {
        id_text.push_str(&format!(
            "prerequisite {} {} {}\n",
            p.name,
            if p.met { "met" } else { "unmet" },
            p.observed
        ));
    }
    id_text.push_str(&format!(
        "block {}\n",
        serde_json::to_string(&block).expect("serializable")
    ));
    id_text.push_str(&format!(
        "parameters {}\n",
        serde_json::to_string(&params).expect("serializable")
    ));
    for f in &files {
        id_text.push_str(&format!(
            "file {} {} {} {}\n",
            f.path,
            f.current,
            f.intended,
            f.action.word()
        ));
    }
    for rel in [
        "spec-spine.toml",
        "rust-toolchain.toml",
        "Cargo.lock",
        ".gitignore",
    ] {
        id_text.push_str(&format!("read {rel} {}\n", observe(&root.join(rel))));
    }
    if let Code::External { workflow, script } = &params.code {
        for rel in [workflow, script] {
            id_text.push_str(&format!(
                "external-read {rel} {}\n",
                observe(&root.join(rel))
            ));
        }
    }
    // Spec 140 section 3.3: the called workflow's bytes are part of what the
    // operator consents to.
    if let Some(workflow) = params.supply_chain.workflow() {
        id_text.push_str(&format!(
            "external-read {workflow} {}\n",
            observe(&root.join(workflow))
        ));
    }
    if let Some(text) = inputs.spec_spine_toml {
        id_text.push_str(&format!("pin-source {}\n", digest_bytes(text.as_bytes())));
    }
    let plan_identity = digest_bytes(id_text.as_bytes());

    let files_outcome = if withheld.is_some() {
        Outcome::new(ResultState::Withheld, "the profile was withheld")
    } else {
        Outcome::new(ResultState::NotRun, "planned, not applied")
    };
    let results = Results::local(
        files_outcome,
        Outcome::new(
            ResultState::NotRun,
            "local checks run only with `--verify-local`",
        ),
    );

    let remote_state = files.iter().find(|f| f.role == Role::RemoteState).map(|f| {
        statecraft_environment::manifest::RemoteStateRecord {
            path: f.path.clone(),
            digest: f.intended.clone(),
            schema: crate::remote_state::SCHEMA.to_string(),
        }
    });
    let runner_obligation = params.runner.obligation();
    Ok(Plan {
        profile: profile.id.clone(),
        revision: profile.revision,
        identity: identity.clone(),
        plan_identity,
        effective: crate::setup_input::effective(&params, &inputs.bound.supplied, &block),
        input: inputs.bound.input.clone(),
        parameters: params,
        files,
        prerequisites,
        withheld,
        commands,
        credential: CREDENTIAL.to_string(),
        credential_command: CREDENTIAL_COMMAND.to_string(),
        remote: remote_obligations()
            .into_iter()
            .chain(runner_obligation)
            .collect(),
        recovered_runner: recovered.as_ref().map(Runner::rendered),
        uncovered_derived,
        supply_chain_note,
        newer_renderable: RENDERABLE
            .into_iter()
            .max()
            .filter(|newest| *newest > profile.revision),
        ignore_fragment: IGNORE_FRAGMENT.to_string(),
        results,
        selection: Some(SetupSelection {
            profile: profile.id.clone(),
            revision: profile.revision,
            identity,
            parameters: block,
            remote_state,
        }),
        before,
    })
}

/// Perform the plan's writes. `write` performs one write and is where the
/// flow observes it; a failure stops the apply where it is, which an
/// interrupted process does too, and the resume record makes the re-run safe.
///
/// Order: the resume record, then each file in plan order, then each
/// `.intended` copy. Manifest entries are recorded in memory; the flow writes
/// the manifest last, then calls [`finish`].
pub fn apply(
    root: &Path,
    plan: &Plan,
    manifest: &mut Manifest,
    now: &str,
    write: &mut dyn FnMut(&Path, &[u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    if plan.withheld.is_some() {
        return Ok(());
    }
    let resume = Resume {
        version: 1,
        plan_identity: plan.plan_identity.clone(),
        paths: plan
            .files
            .iter()
            .filter(|f| f.action.writes())
            .map(|f| ResumePath {
                path: f.path.clone(),
                before: plan
                    .before
                    .get(&f.path)
                    .cloned()
                    .unwrap_or_else(|| "absent".into()),
            })
            .collect(),
    };
    let mut record = serde_json::to_string_pretty(&resume).expect("serializable");
    record.push('\n');
    write(&root.join(RESUME_PATH), record.as_bytes())?;
    for f in plan.files.iter().filter(|f| f.action.writes()) {
        write(&root.join(&f.path), &f.bytes)?;
    }
    for f in &plan.files {
        if let Some(copy) = &f.intended_copy {
            write(&root.join(copy), &f.bytes)?;
        }
    }
    let source = format!("{SOURCE_PREFIX}{}@{}", plan.profile, plan.revision);
    for f in plan.files.iter().filter(|f| f.action.records()) {
        // An entry that already records these bytes from this source is left
        // as it is, so a repeat apply rewrites nothing, not even a date.
        let current = manifest.entry(&f.path).is_some_and(|e| {
            e.class == Class::Managed && e.source.identity == source && e.digest == f.intended
        });
        if current {
            continue;
        }
        manifest.upsert(Entry {
            path: f.path.clone(),
            class: Class::Managed,
            source: Source {
                kind: SourceKind::Template,
                identity: source.clone(),
            },
            digest: f.intended.clone(),
            bytes: f.bytes.len() as u64,
            written_at: now.to_string(),
            transfer: manifest.entry(&f.path).and_then(|e| e.transfer.clone()),
            // A rendered CI file is this product's reference content: an
            // edit to it is drift, never an expected authored input.
            role: statecraft_environment::manifest::Role::Reference,
        });
    }
    if let Some(selection) = &plan.selection {
        manifest.project.setup = Some(selection.clone());
    }
    Ok(())
}

/// Remove the resume record once the manifest is written.
pub fn finish(root: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(root.join(RESUME_PATH)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// `files-installed`, read from the disk after an apply.
pub fn files_installed(root: &Path, plan: &Plan) -> Outcome {
    if plan.withheld.is_some() {
        return Outcome::new(ResultState::Withheld, "the profile was withheld");
    }
    let mut wrong = Vec::new();
    for f in &plan.files {
        match &f.action {
            Action::Conflict { .. } | Action::LeftAlone { .. } | Action::Withheld => {}
            _ => {
                if observe(&root.join(&f.path)) != f.intended {
                    wrong.push(f.path.clone());
                }
            }
        }
    }
    if wrong.is_empty() {
        let named = plan.conflicts().len();
        Outcome::new(
            ResultState::Satisfied,
            if named == 0 {
                "every rendered path has its intended digest".to_string()
            } else {
                format!(
                    "every rendered path has its intended digest, and {named} conflict(s) are named"
                )
            },
        )
    } else {
        Outcome::new(
            ResultState::NotSatisfied,
            format!("not as intended: {}", wrong.join(", ")),
        )
    }
}

/// `local-checks`: run the rendered gate here, both halves.
pub fn local_checks(root: &Path) -> Outcome {
    for half in ["governance", "code"] {
        let out = std::process::Command::new("sh")
            .args(["scripts/statecraft/gate.sh", half])
            .current_dir(root)
            .output();
        match out {
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                return Outcome::new(
                    ResultState::NotSatisfied,
                    format!(
                        "gate.sh {half} exited {}",
                        o.status
                            .code()
                            .map_or_else(|| "by a signal".to_string(), |c| c.to_string())
                    ),
                );
            }
            Err(e) => {
                return Outcome::new(ResultState::NotSatisfied, format!("gate.sh {half}: {e}"));
            }
        }
    }
    Outcome::new(
        ResultState::Satisfied,
        "gate.sh governance and gate.sh code ran here and passed",
    )
}

/// The results after an apply.
pub fn applied_results(root: &Path, plan: &Plan, verify_local: bool) -> Results {
    let files = files_installed(root, plan);
    let local = if verify_local && plan.withheld.is_none() {
        local_checks(root)
    } else {
        Outcome::new(
            ResultState::NotRun,
            "local checks run only with `--verify-local`",
        )
    };
    Results::local(files, local)
}

/// A read-only host the remote results are asked of.
pub trait Host {
    /// A GitHub REST read, by path (`repos/<owner>/<repo>/...`).
    fn get(&self, path: &str) -> Result<serde_json::Value, HostError>;
}

/// Why a host read did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    /// The host answered that the resource does not exist.
    NotFound,
    /// The host could not be asked, or answered something else.
    Unreachable(String),
    /// The host refused the credential's read authority (spec 012 section
    /// 3.2).
    Unauthorized(String),
    /// The host, the repository's plan or the API does not offer it.
    Unsupported(String),
}

impl HostError {
    /// Why, sanitized.
    pub fn reason(&self) -> String {
        match self {
            HostError::NotFound => "not found".to_string(),
            HostError::Unreachable(why) => why.clone(),
            HostError::Unauthorized(why) => format!("unauthorized: {why}"),
            HostError::Unsupported(why) => format!("unsupported: {why}"),
        }
    }
}

/// A `gh api` failure, classified from its error stream alone. The reason
/// keeps only the HTTP status, never a response body, header or credential
/// (spec 012 section 3.2).
pub fn classify_gh_failure(stderr: &str) -> HostError {
    let status = stderr
        .split("HTTP ")
        .skip(1)
        .filter_map(|rest| rest.get(..3))
        .find(|code| code.bytes().all(|b| b.is_ascii_digit()));
    let lower = stderr.to_ascii_lowercase();
    let plan = [
        "upgrade to github",
        "github enterprise",
        "not available for",
        "feature is not available",
    ]
    .iter()
    .any(|m| lower.contains(m));
    match status {
        Some(code @ ("403" | "429")) if code == "429" || lower.contains("rate limit") => {
            HostError::Unreachable(format!("rate limited: HTTP {code}"))
        }
        Some("404") => HostError::NotFound,
        Some(code @ ("401" | "403")) if plan => {
            HostError::Unsupported(format!("HTTP {code}, a plan limitation"))
        }
        Some(code @ ("401" | "403")) => HostError::Unauthorized(format!("HTTP {code}")),
        Some(code) => HostError::Unreachable(format!("HTTP {code}")),
        None if stderr.contains("Not Found") => HostError::NotFound,
        None => HostError::Unreachable("gh exited without an HTTP status".to_string()),
    }
}

/// The real host: `gh api`, read-only, with whatever credential `gh` holds.
/// No secret value is ever requested: a secret read returns its name and
/// dates only.
#[derive(Debug, Clone)]
pub struct GhHost {
    /// The program.
    pub program: String,
}

impl Default for GhHost {
    fn default() -> Self {
        Self {
            program: "gh".to_string(),
        }
    }
}

impl Host for GhHost {
    fn get(&self, path: &str) -> Result<serde_json::Value, HostError> {
        let out = std::process::Command::new(&self.program)
            .args(["api", "-X", "GET", path])
            .output()
            .map_err(|e| HostError::Unreachable(format!("{}: {e}", self.program)))?;
        if out.status.success() {
            return serde_json::from_slice(&out.stdout)
                .map_err(|_| HostError::Unreachable("unparseable gh answer".into()));
        }
        Err(classify_gh_failure(&String::from_utf8_lossy(&out.stderr)))
    }
}

/// `owner/repo` from the `origin` remote, when it is a GitHub URL.
pub fn repository_slug(root: &Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(root)
        .output()
        .ok()?;
    let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let rest = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("git@github.com:"))
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = rest.split('/');
    let (owner, repo) = (parts.next()?, parts.next()?);
    (parts.next().is_none() && !owner.is_empty() && !repo.is_empty())
        .then(|| format!("{owner}/{repo}"))
}

fn head_of(root: &Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The six results, with the remote four asked of `host`, read-only.
/// `head` is the commit the CI and review results are asked about; absent,
/// the work tree's `HEAD`.
pub fn remote_results(
    root: &Path,
    manifest: &Manifest,
    host: &dyn Host,
    head: Option<&str>,
) -> Results {
    let files = installed_from_manifest(root, manifest);
    let local = Outcome::new(
        ResultState::NotRun,
        match manifest
            .project
            .setup
            .as_ref()
            .and_then(authored_content_note)
        {
            Some(note) => format!("`doctor --remote` does not run the local gate; {note}"),
            None => "`doctor --remote` does not run the local gate".to_string(),
        },
    );
    let Some(slug) = repository_slug(root) else {
        let why = "the origin remote is not a GitHub repository this product can name";
        return Results {
            files_installed: files,
            local_checks: local,
            remote_prerequisites: Outcome::new(ResultState::Unverified, why),
            required_checks: Outcome::new(ResultState::Unverified, why),
            ci_executed: Outcome::new(ResultState::Unverified, why),
            ai_review_produced: Outcome::new(ResultState::Unverified, why),
        };
    };
    let branch = manifest
        .project
        .setup
        .as_ref()
        .and_then(|s| s.parameters.get("default_branch"))
        .and_then(|v| v.as_str().map(str::to_string))
        .or_else(|| remote_head(root))
        .unwrap_or_else(|| "main".to_string());
    let head = head
        .map(str::to_string)
        .or_else(|| head_of(root))
        .unwrap_or_default();

    let unverified = |what: &str, e: &HostError| {
        let detail = match e {
            HostError::Unauthorized(why) => {
                format!("{what}: the host refused the credential's read authority ({why})")
            }
            HostError::Unsupported(why) => {
                format!("{what}: the host or plan does not support the read ({why})")
            }
            _ => format!("{what}: the host did not answer ({})", e.reason()),
        };
        Outcome::new(ResultState::Unverified, detail)
    };

    // remote-prerequisites
    let prerequisites = (|| {
        let mut missing = Vec::new();
        match host.get(&format!("repos/{slug}/actions/secrets/{CREDENTIAL}")) {
            Ok(_) => {}
            Err(HostError::NotFound) => missing.push(format!("the secret {CREDENTIAL} is not set")),
            Err(e) => return unverified("the secret", &e),
        }
        match host.get(&format!("repos/{slug}/actions/permissions")) {
            Ok(v) if v["enabled"] == serde_json::json!(true) => {}
            Ok(_) => missing.push("Actions is not enabled".to_string()),
            Err(HostError::NotFound) => missing.push("Actions is not enabled".to_string()),
            Err(e) => return unverified("Actions permissions", &e),
        }
        match host.get(&format!("repos/{slug}/actions/permissions/workflow")) {
            Ok(v) if v["default_workflow_permissions"] == "read" => {}
            Ok(v) => missing.push(format!(
                "the workflow token default is {}",
                v["default_workflow_permissions"]
            )),
            Err(HostError::NotFound) => {
                missing.push("the workflow token default is unknown".into())
            }
            Err(e) => return unverified("workflow permissions", &e),
        }
        match host.get(&format!(
            "repos/{slug}/environments/{EXCEPTION_ENVIRONMENT}"
        )) {
            Ok(v) => {
                let reviewers = v["protection_rules"]
                    .as_array()
                    .is_some_and(|rules| rules.iter().any(|r| r["type"] == "required_reviewers"));
                if !reviewers {
                    missing.push(format!(
                        "the Environment {EXCEPTION_ENVIRONMENT} has no required reviewers"
                    ));
                }
            }
            Err(HostError::NotFound) => missing.push(format!(
                "the Environment {EXCEPTION_ENVIRONMENT} does not exist"
            )),
            Err(e) => return unverified("the exception Environment", &e),
        }
        if missing.is_empty() {
            Outcome::new(
                ResultState::Satisfied,
                format!(
                    "{CREDENTIAL} exists by name, Actions enabled, token read-only, {EXCEPTION_ENVIRONMENT} protected"
                ),
            )
        } else {
            Outcome::new(ResultState::NotSatisfied, missing.join("; "))
        }
    })();

    // required-checks
    let required = match host.get(&format!("repos/{slug}/branches/{branch}/protection")) {
        Ok(v) => {
            let contexts: Vec<String> = v["required_status_checks"]["contexts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str().map(str::to_string))
                .chain(
                    v["required_status_checks"]["checks"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|c| c["context"].as_str().map(str::to_string)),
                )
                .collect();
            let gate = contexts.iter().any(|c| c == "ci-gate");
            // Revision 2, item 3: the required check names its source. A
            // context without an app, or with another app, is satisfied by a
            // status any token with write access can post.
            let bound = v["required_status_checks"]["checks"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|c| {
                    c["context"] == "ci-gate" && c["app_id"] == serde_json::json!(GATE_APP_ID)
                });
            let owners = v["required_pull_request_reviews"]["require_code_owner_reviews"]
                == serde_json::json!(true);
            match (gate, bound, owners) {
                (true, true, true) => Outcome::new(
                    ResultState::Satisfied,
                    format!("{branch} requires ci-gate from GitHub Actions and code-owner review"),
                ),
                _ => Outcome::new(
                    ResultState::NotSatisfied,
                    format!(
                        "{branch}: ci-gate required: {gate}; ci-gate bound to GitHub Actions (app id {GATE_APP_ID}): {bound}; code-owner review required: {owners}"
                    ),
                ),
            }
        }
        Err(HostError::NotFound) => Outcome::new(
            ResultState::NotSatisfied,
            format!("{branch} has no branch protection"),
        ),
        Err(e) => unverified("branch protection", &e),
    };

    // ci-executed
    let ci = match host.get(&format!(
        "repos/{slug}/commits/{head}/check-runs?check_name=ci-gate"
    )) {
        Ok(v) => {
            let runs = v["check_runs"].as_array().cloned().unwrap_or_default();
            let success = runs.iter().any(|r| r["conclusion"] == "success");
            if success {
                Outcome::new(
                    ResultState::Satisfied,
                    format!("a ci-gate run succeeded for {head}"),
                )
            } else if runs.is_empty() {
                Outcome::new(
                    ResultState::NotSatisfied,
                    format!("no ci-gate run exists for {head}"),
                )
            } else {
                let seen: Vec<String> = runs
                    .iter()
                    .map(|r| {
                        r["conclusion"]
                            .as_str()
                            .or(r["status"].as_str())
                            .unwrap_or("unknown")
                            .to_string()
                    })
                    .collect();
                Outcome::new(
                    ResultState::NotSatisfied,
                    format!("ci-gate for {head} ended: {}", seen.join(", ")),
                )
            }
        }
        Err(HostError::NotFound) => Outcome::new(
            ResultState::NotSatisfied,
            format!("{head} is not known to the host"),
        ),
        Err(e) => unverified("check runs", &e),
    };

    // ai-review-produced
    let review = match host.get(&format!(
        "repos/{slug}/actions/artifacts?name=statecraft-ai-review-{head}"
    )) {
        Ok(v) => {
            let count = v["total_count"].as_u64().unwrap_or(0);
            if count > 0 {
                let id = v["artifacts"][0]["id"].clone();
                Outcome::new(
                    ResultState::Satisfied,
                    format!(
                        "evidence artifact statecraft-ai-review-{head} exists (id {id}); its result is in the record and the pull-request comment"
                    ),
                )
            } else {
                Outcome::new(
                    ResultState::NotSatisfied,
                    format!("no evidence artifact for {head}"),
                )
            }
        }
        Err(HostError::NotFound) => Outcome::new(
            ResultState::NotSatisfied,
            format!("no evidence artifact for {head}"),
        ),
        Err(e) => unverified("artifacts", &e),
    };

    Results {
        files_installed: files,
        local_checks: local,
        remote_prerequisites: prerequisites,
        required_checks: required,
        ci_executed: ci,
        ai_review_produced: review,
    }
}

/// `doctor --remote`: the six results and the desired-state comparison
/// (spec 012 section 3.2). A local finding about the document is raised
/// before any host is asked, so the host is then asked nothing.
pub fn remote_report(
    root: &Path,
    manifest: &Manifest,
    host: &dyn Host,
    head: Option<&str>,
) -> (Results, crate::remote_state::Comparison) {
    let local = crate::remote_state::read_local(root, manifest);
    if let Err(finding) = &local {
        let why = format!("no host was asked: {finding}");
        let results = Results {
            files_installed: installed_from_manifest(root, manifest),
            local_checks: Outcome::new(
                ResultState::NotRun,
                "`doctor --remote` does not run the local gate",
            ),
            remote_prerequisites: Outcome::new(ResultState::Unverified, why.clone()),
            required_checks: Outcome::new(ResultState::Unverified, why.clone()),
            ci_executed: Outcome::new(ResultState::Unverified, why.clone()),
            ai_review_produced: Outcome::new(ResultState::Unverified, why),
        };
        return (results, crate::remote_state::compare(local, None, host));
    }
    let results = remote_results(root, manifest, host, head);
    let slug = repository_slug(root);
    let comparison = crate::remote_state::compare(local, slug.as_deref(), host);
    (results, comparison)
}

/// `files-installed`, from the manifest's profile entries and the disk.
pub fn installed_from_manifest(root: &Path, manifest: &Manifest) -> Outcome {
    if manifest.project.setup.is_none() {
        return Outcome::new(ResultState::NotSatisfied, "no setup profile is selected");
    }
    let mut wrong = Vec::new();
    let mut count = 0;
    for e in manifest
        .entries
        .iter()
        .filter(|e| e.source.identity.starts_with(SOURCE_PREFIX))
    {
        count += 1;
        if observe(&root.join(&e.path)) != e.digest {
            wrong.push(e.path.clone());
        }
    }
    if count == 0 {
        Outcome::new(ResultState::NotSatisfied, "no profile file is recorded")
    } else if wrong.is_empty() {
        Outcome::new(
            ResultState::Satisfied,
            format!("{count} recorded profile file(s) have their recorded digest"),
        )
    } else {
        Outcome::new(
            ResultState::NotSatisfied,
            format!("differs from the record: {}", wrong.join(", ")),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_parameter_is_known_and_every_one_renders() {
        let profile = Profile::registered();
        let dir = tempfile::tempdir().unwrap();
        let manifest = Manifest::new(statecraft_environment::manifest::Pins {
            product: "0".into(),
            spec_spine: "0".into(),
            adapters: Default::default(),
            producer: None,
        });
        let block = BTreeMap::new();
        let plan = plan(&Inputs {
            root: dir.path(),
            profile: &profile,
            block: &block,
            manifest: &manifest,
            spec_spine_toml: Some("[meta]\nrequired_version = \"=0.25.0\"\n"),
            bound: &crate::setup_input::Bound::with_producer("0.25.0"),
        })
        .unwrap();
        for f in &plan.files {
            let text = String::from_utf8(f.bytes.clone()).unwrap();
            assert!(!text.contains(MARK), "{} keeps a parameter", f.path);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_pin_is_adopted_and_unmet() {
        use std::os::unix::fs::symlink;

        let profile = Profile::registered();
        let dir = tempfile::tempdir().unwrap();
        symlink("missing", dir.path().join("spec-spine.toml")).unwrap();
        let manifest = Manifest::new(statecraft_environment::manifest::Pins {
            product: "0".into(),
            spec_spine: "0".into(),
            adapters: Default::default(),
            producer: None,
        });
        let block = BTreeMap::new();
        let plan = plan(&Inputs {
            root: dir.path(),
            profile: &profile,
            block: &block,
            manifest: &manifest,
            spec_spine_toml: None,
            bound: &crate::setup_input::Bound::with_producer("0.25.0"),
        })
        .unwrap();
        let pin = plan
            .prerequisites
            .iter()
            .find(|p| p.name == "an exact spec-spine pin")
            .unwrap();
        assert!(!pin.met);
        assert_eq!(pin.owner, crate::prerequisite::PROJECT_OWNER);
        assert!(pin.observed.contains("absent"), "{}", pin.observed);
        assert!(plan.withheld.is_some());
    }

    /// Spec 041 AC-PATHS, the renderer's half: every invalid selection
    /// refuses the plan, a valid literal list round-trips sorted, and the
    /// policy persists it for the review to read at the base.
    #[test]
    fn review_context_paths_are_validated_and_persisted() {
        let dir = tempfile::tempdir().unwrap();
        let one = |v: serde_json::Value| {
            let mut m = BTreeMap::new();
            m.insert("review.context_paths".to_string(), v);
            parameters(dir.path(), &m, ".statecraft/derived")
        };
        for (bad, why) in [
            ("docs/../AGENTS.md", "`..`"),
            ("/etc/passwd", "absolute"),
            ("docs/*.md", "character"),
            ("docs/[a].md", "character"),
            ("-x", "hyphen"),
            ("", "empty"),
            ("docs//a.md", "empty segment"),
            ("docs/a.md/", "empty segment"),
            ("./a.md", "`.`"),
            (".git/config", "`.git`"),
            ("a/.git/x", "`.git`"),
            (".statecraft/state/x", "runtime or derived"),
            (".statecraft/derived/x", "runtime or derived"),
            ("docs/a\tb.md", "character"),
            ("docs/caf\u{e9}.md", "character"),
        ] {
            let err = one(serde_json::json!([bad])).unwrap_err();
            assert!(err.contains(why), "{bad}: {err}");
        }
        let err = one(serde_json::json!(["a.md", "a.md"])).unwrap_err();
        assert!(err.contains("twice"), "{err}");
        let many: Vec<String> = (0..=MAX_CONTEXT_PATHS)
            .map(|i| format!("d/{i}.md"))
            .collect();
        assert!(
            one(serde_json::json!(many))
                .unwrap_err()
                .contains("over the 32")
        );
        assert!(one(serde_json::json!("a.md")).is_err());
        assert!(one(serde_json::json!([1])).is_err());
        let ok = one(serde_json::json!(["specs/024-x/spec.md", "AGENTS.md"])).unwrap();
        assert_eq!(ok.context_paths, ["AGENTS.md", "specs/024-x/spec.md"]);
        assert_eq!(
            one(serde_json::json!([])).unwrap().context_paths,
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_identity_moves_with_a_byte() {
        let a = Profile::registered();
        let mut b = a.clone();
        b.templates[0].body.push(' ');
        assert_ne!(a.identity(), b.identity());
        assert_eq!(a.identity(), Profile::registered().identity());
    }

    #[test]
    fn an_exact_pin_is_read_as_the_install_script_reads_it() {
        assert_eq!(
            exact_pin("[meta]\nrequired_version = \"=0.25.0\"\n").unwrap(),
            "0.25.0"
        );
        assert!(exact_pin("[meta]\n# required_version = \"=0.25.0\"\n").is_err());
        assert!(exact_pin("[meta]\nrequired_version = \"0.25.0\"\n").is_err());
        assert!(exact_pin("[meta]\nrequired_version = \"=0.25\"\n").is_err());
        assert!(exact_pin("[other]\nrequired_version = \"=0.25.0\"\n").is_err());
    }

    #[test]
    fn unknown_and_unoptional_parameters_refuse() {
        let dir = tempfile::tempdir().unwrap();
        let one = |k: &str, v: serde_json::Value| {
            let mut m = BTreeMap::new();
            m.insert(k.to_string(), v);
            parameters(dir.path(), &m, ".statecraft/derived")
        };
        assert!(one("command", serde_json::json!("make")).is_err());
        assert!(one("jobs.code.enabled", serde_json::json!(false)).is_err());
        assert!(one("review.diff_cap", serde_json::json!(0)).is_err());
        assert!(one("review.exclude", serde_json::json!(["../x"])).is_err());
        assert!(one("default_branch", serde_json::json!("main; rm")).is_err());
        assert_eq!(
            one("review.diff_cap", serde_json::json!(150))
                .unwrap()
                .diff_cap,
            150
        );
    }

    /// Spec 169 section 3.5: the approval App is optional and serialized as an object.
    #[test]
    fn approval_app_parameter_is_optional_and_structured() {
        let dir = tempfile::tempdir().unwrap();
        for id in [None, Some(1), Some(u64::MAX)] {
            let block = id
                .map(|id| {
                    (
                        "governance.approval_app".to_string(),
                        serde_json::json!({"id": id}),
                    )
                })
                .into_iter()
                .collect();
            let p = parameters(dir.path(), &block, ".statecraft/derived").unwrap();
            assert_eq!(p.approval_app.as_ref().map(|app| app.id), id);
            let value = serde_json::to_value(&p).unwrap();
            assert_eq!(
                value.get("approvalApp").cloned(),
                id.map(|id| serde_json::json!({"id": id}))
            );
        }
    }

    /// Spec 206 R-4: `governance.spec_records` is one to eight section names,
    /// carried in the policy as `specRecords`, and refused in every other form.
    #[test]
    fn spec_records_are_section_names() {
        let dir = tempfile::tempdir().unwrap();
        let one = |v: serde_json::Value| {
            parameters(
                dir.path(),
                &BTreeMap::from([("governance.spec_records".to_string(), v)]),
                ".statecraft/derived",
            )
        };
        let long = "\u{e9}".repeat(MAX_SPEC_RECORD);
        for good in [
            serde_json::json!(["Decisions"]),
            serde_json::json!(["Resolved decisions", "No. 5", "Build log", long]),
            serde_json::json!(
                (0..MAX_SPEC_RECORDS)
                    .map(|n| format!("S{n}"))
                    .collect::<Vec<_>>()
            ),
        ] {
            let p = one(good.clone()).unwrap();
            assert_eq!(serde_json::to_value(&p).unwrap()["specRecords"], good);
        }
        for bad in [
            serde_json::json!("Decisions"),
            serde_json::json!([]),
            serde_json::json!(null),
            serde_json::json!(
                (0..=MAX_SPEC_RECORDS)
                    .map(|n| format!("S{n}"))
                    .collect::<Vec<_>>()
            ),
            serde_json::json!([1]),
            serde_json::json!([""]),
            serde_json::json!([format!("{long}x")]),
            serde_json::json!(["a\nb"]),
            serde_json::json!(["a\u{2028}b"]),
            serde_json::json!([" Decisions"]),
            serde_json::json!(["5. Decisions"]),
            serde_json::json!(["Verification"]),
            serde_json::json!(["Decisions", "Decisions"]),
        ] {
            let why = one(bad.clone()).unwrap_err();
            assert!(why.contains("governance.spec_records"), "{bad}: {why}");
        }
        let none = serde_json::to_value(
            parameters(dir.path(), &BTreeMap::new(), ".statecraft/derived").unwrap(),
        )
        .unwrap();
        assert!(none.get("specRecords").is_none(), "{none}");
    }

    /// Spec 119 R-1: `governance.owner_signers` is one to eight bare SSH
    /// public keys, kept in the order declared and rendered into the policy
    /// as `ownerSigners`; a project that pins none renders no such member.
    #[test]
    fn owner_signers_are_bare_public_keys() {
        let dir = tempfile::tempdir().unwrap();
        let one = |v: serde_json::Value| {
            parameters(
                dir.path(),
                &BTreeMap::from([("governance.owner_signers".to_string(), v)]),
                ".statecraft/derived",
            )
        };
        let key = |n: usize| format!("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI{n}");
        let defaults = parameters(dir.path(), &BTreeMap::new(), ".statecraft/derived").unwrap();
        assert!(defaults.owner_signers.is_empty());
        let rendered = serde_json::to_value(&defaults).unwrap();
        assert!(rendered.get("ownerSigners").is_none(), "{rendered}");

        for kind in OWNER_SIGNER_TYPES {
            let entry = format!("{kind} AAAA+/09az==");
            let p = one(serde_json::json!([entry])).unwrap();
            assert_eq!(p.owner_signers, vec![entry.clone()]);
            assert_eq!(
                serde_json::to_value(&p).unwrap()["ownerSigners"],
                serde_json::json!([entry])
            );
        }
        let eight: Vec<String> = (0..MAX_OWNER_SIGNERS).map(key).collect();
        assert_eq!(one(serde_json::json!(eight)).unwrap().owner_signers, eight);
        let nine: Vec<String> = (0..=MAX_OWNER_SIGNERS).map(key).collect();
        assert!(one(serde_json::json!(nine)).is_err());

        for refused in [
            serde_json::json!([]),
            serde_json::json!("ssh-ed25519 AAAA"),
            serde_json::json!([7]),
            serde_json::json!([key(1), key(1)]),
            serde_json::json!(["ssh-ed25519 AAAA owner@host"]),
            serde_json::json!(["cert-authority ssh-ed25519 AAAA"]),
            serde_json::json!(["namespaces=\"git\" ssh-ed25519 AAAA"]),
            serde_json::json!(["ssh-dss AAAA"]),
            serde_json::json!(["ssh-ed25519"]),
            serde_json::json!(["ssh-ed25519 "]),
            serde_json::json!(["ssh-ed25519 AA=AA"]),
            serde_json::json!(["ssh-ed25519 AAAA==="]),
            serde_json::json!(["ssh-ed25519 AAAA\nssh-ed25519 BBBB"]),
            serde_json::json!(["ssh-ed25519\tAAAA"]),
            serde_json::json!([" ssh-ed25519 AAAA"]),
        ] {
            assert!(one(refused.clone()).is_err(), "{refused}");
        }
    }

    /// Spec 017: 3000 is the inherited review limit, while an explicit value
    /// remains an operator choice.
    #[test]
    fn review_budget_parameters_are_validated_and_defaulted() {
        let dir = tempfile::tempdir().unwrap();
        let one = |k: &str, v: serde_json::Value| {
            parameters(
                dir.path(),
                &BTreeMap::from([(k.to_string(), v)]),
                ".statecraft/derived",
            )
        };
        // Revision 12 (spec 024): the token budget is the cap, and an absent
        // review.diff_cap renders the added-line backstop, the maximum.
        let defaults = parameters(dir.path(), &BTreeMap::new(), ".statecraft/derived").unwrap();
        assert_eq!(defaults.diff_cap, 20000);
        assert_eq!(defaults.context_tokens, 200_000);
        assert_eq!(defaults.max_calls, 4);
        assert_eq!(defaults.deletion_cap, 20_000);
        assert!(defaults.require_ratified);
        // An explicit cap is the operator's and is kept (spec 017 3.2).
        assert_eq!(
            one("review.diff_cap", serde_json::json!(2000))
                .unwrap()
                .diff_cap,
            2000
        );
        for (k, lo, hi) in [
            ("review.context_tokens", 16_000, 2_000_000),
            ("review.max_calls", 1, 16),
            ("review.deletion_cap", 1_000, 200_000),
        ] {
            assert!(one(k, serde_json::json!(lo)).is_ok(), "{k} {lo}");
            assert!(one(k, serde_json::json!(hi)).is_ok(), "{k} {hi}");
            assert!(one(k, serde_json::json!(lo - 1)).is_err(), "{k} below");
            assert!(one(k, serde_json::json!(hi + 1)).is_err(), "{k} above");
            assert!(one(k, serde_json::json!("4")).is_err(), "{k} a string");
        }
        assert!(
            !one("governance.require_ratified", serde_json::json!(false))
                .unwrap()
                .require_ratified
        );
        assert!(one("governance.require_ratified", serde_json::json!("no")).is_err());
    }

    #[test]
    fn revision_four_parameters_are_validated_and_default_to_revision_three() {
        let dir = tempfile::tempdir().unwrap();
        let with = |pairs: &[(&str, serde_json::Value)]| {
            let m: BTreeMap<String, serde_json::Value> = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect();
            parameters(dir.path(), &m, ".statecraft/derived")
        };
        let d = with(&[]).unwrap();
        assert!(!d.enforce_coverage && !d.authored_content_text);
        assert!(!d.gate_each_commit && !d.require_signed_commits);
        assert!(
            d.require_default_base,
            "the one new refusal is on by default"
        );
        assert_eq!(d.authored_content, None);
        assert_eq!(commands(), commands_for(&d));

        for key in [
            "governance.enforce_coverage",
            "governance.authored_content_text",
            "governance.gate_each_commit",
            "governance.require_signed_commits",
            "governance.require_default_base",
            "governance.fail_on_unresolved",
        ] {
            assert!(with(&[(key, serde_json::json!("yes"))]).is_err(), "{key}");
        }
        for bad in ["../x.sh", "/abs.sh", "-x.sh", "a b.sh", "dir/", ""] {
            assert!(
                with(&[("governance.authored_content", serde_json::json!(bad))]).is_err(),
                "{bad}"
            );
        }
        // The text mode is the declared script's, so it needs one.
        let err =
            with(&[("governance.authored_content_text", serde_json::json!(true))]).unwrap_err();
        assert!(err.contains("needs governance.authored_content"), "{err}");
        let p = with(&[
            (
                "governance.authored_content",
                serde_json::json!("scripts/check.sh"),
            ),
            ("governance.authored_content_text", serde_json::json!(true)),
            ("governance.enforce_coverage", serde_json::json!(true)),
        ])
        .unwrap();
        let c = commands_for(&p);
        assert_eq!(
            c["governance"][2],
            serde_json::json!([".bin/spec-spine", "index", "coverage", "--fail-on-untraced"])
        );
        assert_eq!(c["governance"][4], serde_json::json!(["scripts/check.sh"]));
    }

    /// Spec 010: `governance.fail_on_unresolved` defaults to `true`, and
    /// `false` drops only `--fail-on-unresolved` from the policy's commands.
    #[test]
    fn fail_on_unresolved_is_a_boolean_that_defaults_to_true() {
        let dir = tempfile::tempdir().unwrap();
        let with = |value: Option<serde_json::Value>| {
            let m: BTreeMap<String, serde_json::Value> = value
                .map(|v| ("governance.fail_on_unresolved".to_string(), v))
                .into_iter()
                .collect();
            parameters(dir.path(), &m, ".statecraft/derived")
        };
        let d = with(None).unwrap();
        assert!(d.fail_on_unresolved);
        assert_eq!(with(Some(serde_json::json!(true))).unwrap(), d);
        for bad in [
            serde_json::json!("false"),
            serde_json::json!(0),
            serde_json::Value::Null,
        ] {
            let err = with(Some(bad)).unwrap_err();
            assert!(err.contains("must be true or false"), "{err}");
        }
        let off = with(Some(serde_json::json!(false))).unwrap();
        assert!(!off.fail_on_unresolved);
        let (on, off) = (commands_for(&d), commands_for(&off));
        assert_eq!(
            on["governance"][3],
            serde_json::json!([".bin/spec-spine", "index", "check", "--fail-on-unresolved"])
        );
        assert_eq!(
            off["governance"][3],
            serde_json::json!([".bin/spec-spine", "index", "check"])
        );
        let mut rest = on.clone();
        rest["governance"][3] = off["governance"][3].clone();
        assert_eq!(rest, off, "nothing else in the selections moves");
    }

    #[test]
    fn extra_required_jobs_are_validated() {
        let dir = tempfile::tempdir().unwrap();
        let wf = dir.path().join(".github/workflows");
        std::fs::create_dir_all(&wf).unwrap();
        std::fs::write(wf.join("deny.yml"), "on:\n  workflow_call:\n").unwrap();
        let with = |v: serde_json::Value| {
            let mut m = BTreeMap::new();
            m.insert("ci.extra_required_jobs".to_string(), v);
            parameters(dir.path(), &m, ".statecraft/derived")
        };
        let job = |j: &str, w: &str| serde_json::json!([{"job": j, "workflow": w}]);
        let ok = with(job("deny", ".github/workflows/deny.yml")).unwrap();
        assert_eq!(
            ok.extra_required_jobs,
            vec![ExtraJob {
                job: "deny".into(),
                workflow: ".github/workflows/deny.yml".into()
            }]
        );
        assert!(
            with(serde_json::json!([]))
                .unwrap()
                .extra_required_jobs
                .is_empty()
        );
        for (bad, why) in [
            (serde_json::json!("deny"), "must be a list"),
            (serde_json::json!(["deny"]), "objects"),
            (serde_json::json!([{"job": "deny"}]), "a string `workflow`"),
            (
                serde_json::json!([{"job": "deny", "workflow": ".github/workflows/deny.yml", "if": "x"}]),
                "unknown key",
            ),
            (
                job("1deny", ".github/workflows/deny.yml"),
                "not a GitHub job id",
            ),
            (
                job("de ny", ".github/workflows/deny.yml"),
                "not a GitHub job id",
            ),
            (
                job("ci-gate", ".github/workflows/deny.yml"),
                "the profile renders",
            ),
            (
                job("code", ".github/workflows/deny.yml"),
                "the profile renders",
            ),
            (job("deny", "deny.yml"), "directly under"),
            (
                job("deny", ".github/workflows/sub/deny.yml"),
                "directly under",
            ),
            (job("deny", ".github/workflows/../x.yml"), "directly under"),
            (job("deny", ".github/workflows/deny.txt"), "directly under"),
            (
                job("deny", ".github/workflows/statecraft-ci.yml"),
                "the profile renders",
            ),
            (
                job("deny", ".github/workflows/absent.yml"),
                "does not exist",
            ),
            (
                serde_json::json!([
                    {"job": "deny", "workflow": ".github/workflows/deny.yml"},
                    {"job": "deny", "workflow": ".github/workflows/deny.yml"}
                ]),
                "declared twice",
            ),
        ] {
            let err = with(bad.clone()).unwrap_err();
            assert!(err.contains(why), "{bad}: {err}");
        }
    }

    #[test]
    fn doctor_names_the_authored_content_step() {
        let mut s = SetupSelection {
            profile: PROFILE_ID.into(),
            revision: 3,
            identity: String::new(),
            parameters: BTreeMap::new(),
            remote_state: None,
        };
        assert_eq!(authored_content_note(&s), None);
        s.revision = REVISION;
        assert!(
            authored_content_note(&s)
                .unwrap()
                .contains("not declared, so no authored-content step runs")
        );
        s.parameters.insert(
            "governance.authored_content".into(),
            serde_json::json!(AUTHORED_CONTENT_SCRIPT),
        );
        assert!(
            authored_content_note(&s)
                .unwrap()
                .contains("refuses when it is absent or not executable")
        );
    }
}
