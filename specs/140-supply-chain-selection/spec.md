---
id: "140-supply-chain-selection"
title: "Setup profile revision 40: ci.supply_chain selects the cargo supply-chain job, a project-owned workflow behind it, or none"
status: approved
implementation: in-progress
created: "2026-12-10"
summary: >
  Amends specs 002 and 044. From revision 22 the required supply-chain job
  runs cargo-deny, cargo-audit and cargo-vet, and the profile is withheld
  without a committed deny.toml, so a governed repository with no Cargo
  workspace cannot select any revision from 22 on: deny.toml does not help,
  because cargo deny has no manifest to read. Revision 40 adds the setup
  parameter ci.supply_chain, mirroring ci.code: cargo, the default, keeps
  revision 39's job and its deny.toml prerequisite; external renders the
  required supply-chain job as a call of a reusable workflow the project
  owns; none renders a job that passes and says so, and ci-gate's summary
  states on every run that the check is off. The selection is never
  inferred from the tree. It is rendered into the policy, so changing it is
  an authority change.
amends:
  - "002-environment-lifecycle"
  - "044-supply-chain-profile"
extends:
  # The parameter, the prerequisite rule, the revision and its obligation
  # line, the two rendered supply-chain jobs, ci-gate.sh's summary line, and
  # the tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "032-external-code-profile"
  - "044-supply-chain-profile"
  - "045-one-yaml-reader"
  - "059-job-level-concurrency"
  - "067-post-merge-push"
  - "086-declared-runner"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The setup parameter ci.supply_chain is exactly one of {\"kind\":\"cargo\"}, {\"kind\":\"none\"} or {\"kind\":\"external\",\"workflow\":<path>}; absent means cargo; the workflow is validated as ci.code's is (a regular contained file directly under .github/workflows/, not one the profile renders, with on: workflow_call and nonempty jobs, declaring the post_merge input where spec 067 requires it); anything else refuses the plan; nothing about the target's files chooses the kind."
    anchor: "3-1-the-parameter"
  - id: "R-2"
    kind: requirement
    text: "Under cargo the supply-chain job and the deny.toml prerequisite of spec 044 are revision 39's, byte for byte apart from the revision and identity; under external and none the deny.toml prerequisite is not observed and an absent deny.toml withholds nothing."
    anchor: "3-2-cargo"
  - id: "R-3"
    kind: requirement
    text: "Under external the required supply-chain job is rendered as a call of the declared workflow with contents: read, no inherited secrets, the job concurrency of spec 059 and the post-merge condition and input of spec 067 as an external code call has them; the workflow is recorded in the policy as jobs.supply-chain.workflow and is a prerequisite of the plan."
    anchor: "3-3-external"
  - id: "R-4"
    kind: requirement
    text: "Under none the supply-chain job checks out nothing, installs nothing and runs one step that writes the line - supply-chain: off (ci.supply_chain is none) to the job summary, prints supply-chain: off (ci.supply_chain is none) to its log, and exits 0; ci-gate, on every event, reads the selection from the policy at the base and writes one summary line stating that the supply-chain check is off whenever it is none."
    anchor: "3-4-none"
  - id: "R-5"
    kind: requirement
    text: "The selection is rendered into the policy as parameters.supplyChain and jobs.supply-chain.mode, so a pull request that changes it changes the policy and is an authority change judged by the base; supply-chain stays a required need of ci-gate under every kind and cannot be disabled."
    anchor: "3-5-authority"
  - id: "R-6"
    kind: requirement
    text: "Every plan carries a revision 40 line among its obligations; a revision 39 project that does not set ci.supply_chain upgrades in one ordinary plan in which the CI workflow and ci-gate.sh are the only templates that change beyond the revision and identity they name; no required remote check and no branch-protection authority changes."
    anchor: "3-6-the-revision-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "A target with no Cargo.toml, no Cargo.lock and no deny.toml plans revision 40 unwithheld under external and under none, and is withheld under cargo naming deny.toml; each malformed ci.supply_chain refuses; external renders the call and records the workflow; none renders the passing step and ci-gate's off line under a base that says none and not otherwise; changing the kind is an authority change; in the same no-Cargo fixture the run steps of workflow-lint, sg-scan and secret-scan invoke no cargo and read no Cargo file, and run with stub tools to the result a Rust target gets; a revision 39 project upgrades."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
---

# 140: Setup profile revision 40: ci.supply_chain selects cargo, external or none

## 1. Purpose

Spec 044 made `supply-chain` a required job of every target from revision 22
(`SUPPLY_CHAIN_SINCE` in `setup.rs`) and `deny.toml` a prerequisite: a plan for a target
without one withholds the whole profile. Its job runs `cargo deny --locked
check all` unconditionally.

Issue #658 reports a spec-spine governed repository holding two pnpm
workspaces, with no `Cargo.toml` and `ci.code` already `external`, held at
revision 17. Committing a `deny.toml` would meet the prerequisite and the job
would still fail: `cargo deny` has no manifest, and its self-hosted runners
have no `cargo`. The only way forward is a hand edit of a managed workflow,
the divergence the profile exists to prevent.

`ci.code` already answers the same question for the code job (spec 032).
This revision gives the supply-chain job the same three-way answer.

## 2. Territory

This spec establishes no file. It changes the `statecraft-ci.yml` and
`ci-gate.sh` templates under
`crates/statecraft-home/profiles/github-actions-rust/`, the revision, its
obligation line, the parameter and the prerequisite rule in
`crates/statecraft-home/src/setup.rs` and `setup_input.rs`, and the tests
under `crates/statecraft-home/tests/`. The implementing change declares its
additive `extends` edge on `crates/statecraft-home/`; a draft declares none.

## 3. Behavior

### 3.1 The parameter

`ci.supply_chain` is an object with a `kind`:

```json
{"kind":"cargo"}
{"kind":"none"}
{"kind":"external","workflow":".github/workflows/project-supply-chain.yml"}
```

Absent means `{"kind":"cargo"}`. `cargo` and `none` carry no other key;
`external` carries exactly `workflow`. The workflow is validated by the rules
`ci.code`'s workflow already meets (spec 032 section 3.1, spec 045 section
3.2): a regular file directly under `.github/workflows/`, contained in the
target, not a workflow the profile renders, not the workflow `ci.code` or
`ci.extra_required_jobs` names, parsed by the one YAML reader with
`on: workflow_call` and a nonempty `jobs`; and, where spec 067 passes
`post_merge`, declaring that boolean input. Anything else refuses the plan
with the key and the reason.

The kind is chosen only by the declaration. The planner does not read
`Cargo.toml`, `Cargo.lock` or any package manifest to choose or to change it.

### 3.2 cargo

Under `cargo` the job is revision 39's: the pinned cargo-deny, cargo-audit
and cargo-vet, the mandatory `deny.toml` step and the two optional steps,
and the plan is withheld without a committed `deny.toml` (spec 044 section
3.2). Nothing of that job changes in this revision.

Under `external` and `none` the `deny.toml` prerequisite is not observed: an
absent `deny.toml` withholds nothing, and a present one is not read. The
policy-isolation guard of spec 044 section 3.3 is unchanged under every
kind: `deny.toml`, `.cargo/audit.toml` and `supply-chain/` stay in its
policy class.

### 3.3 external

The required job keeps its id and name, `supply-chain`, and becomes a call of
the project's workflow:

```yaml
  supply-chain:
    name: supply-chain
    uses: ./.github/workflows/project-supply-chain.yml # zizmor: ignore[self-repository]
    permissions:
      contents: read
```

with the job concurrency of spec 059 and, under a post-merge push, the
condition and `post_merge` input an external `code` call carries (spec 067).
No secret is inherited and no other permission is granted. The project's
workflow judges its own ecosystem's dependencies (for example `pnpm audit`);
a skipped or cancelled call blocks `ci-gate` like any required job.

The workflow is a prerequisite of the plan (a missing one withholds the
profile, as for `ci.code`) and is listed in the policy as
`jobs.supply-chain.workflow`. Its bytes participate in the plan identity.

### 3.4 none

The job stays, with its id, name, runner and concurrency, and one step:

```sh
echo "- supply-chain: off (ci.supply_chain is none)" >> "$GITHUB_STEP_SUMMARY"
echo "supply-chain: off (ci.supply_chain is none)"
```

It checks out nothing and installs nothing, and it succeeds.

`ci-gate.sh` reads `parameters.supplyChain` from the policy at the base, as
it reads every rule. When the kind is `none` it writes, on every event and
whatever else it decides, one line to its summary:

```text
supply-chain: off (ci.supply_chain is none in the policy at the base); no dependency check judged this change
```

A base policy with no `supplyChain` member reads as `cargo`.

### 3.5 Authority

The selection is rendered into the policy as `parameters.supplyChain` and
`jobs.supply-chain.mode` (`cargo`, `external` or `none`). The policy is in
the authority set, so a pull request that moves a repository from `cargo` to
`none` or to `external`, or names another workflow, is an authority change
and needs the owner exception; the base judges it. `supply-chain` stays a
required need of `ci-gate` on every event under every kind, and
`jobs.supply-chain.enabled` still refuses (spec 044 section 3.7).

### 3.6 The revision and the upgrade

The profile becomes revision 40 with a new identity, and every plan carries
an obligation line for it. A revision 39 project that does not set
`ci.supply_chain` upgrades in one ordinary plan in which only the CI
workflow (its revision and identity) and `ci-gate.sh` (the summary line)
change; a second plan writes nothing. A project held below revision 22 by
the `deny.toml` prerequisite reaches 40 by declaring `external` or `none` in
the same plan. No required remote check and no branch-protection authority
changes: the required context is still `ci-gate`.

### 3.7 The other revision 22 jobs on a tree with no Cargo workspace

`workflow-lint`, `sg-scan` and `secret-scan` invoke no `cargo` and read no
Cargo file, but they have been exercised only on Rust targets. The
implementation adds a fixture with no `Cargo.toml`, no `Cargo.lock`, no
`rust-toolchain.toml` and `ci.code` external, renders revision 40 under
`none`, asserts that no run script of those three jobs, of `governance` or
of `preflight` names `cargo` or a Cargo file, and runs those three jobs'
check steps in the fixture with stub tools on `PATH`, expecting what a Rust
target gets.

## 4. Out of scope

- An ecosystem-neutral profile (issue #658's third direction).
- Inferring the kind from an absent `Cargo.lock` (its first direction).
- A local `gate.sh` mode for the supply-chain check; there is none today.
- Pinning or verifying the tools a project's external workflow installs.

## 5. Resolved decisions

**2026-12-10 (owner's decision): an explicit parameter, and only that.**
Of issue #658's three directions the owner chose the second:
`ci.supply_chain = cargo | external | none`, default `cargo`, with no
inference from an absent `Cargo.lock`. `deny.toml` is a prerequisite only
under `cargo`; `external` mirrors `ci.code = external`; under `none` the job
passes and the gate's summary always says the check is off; the selection is
in the policy, so changing it is an authority change; and the other revision
22 jobs get a fixture with no Cargo workspace. The owner confirmed the
recommendation in session on 2026-12-10.

**2026-12-10: `none` keeps the job.** Removing it would change the required
needs of `ci-gate` per project; a job that passes and says why keeps the
gate's shape and leaves a line in every run that a reader cannot miss.

**2026-12-10: an object, like `ci.code`.** `external` needs a workflow, and
one shape for all three kinds keeps the parameter one key.

**2026-12-10 (owner's decision): `cargo` on a tree with no `Cargo.toml` is a
note only.** Former section 6 item 1. The owner took the recommendation: the
plan reports one line (`ci.supply_chain is cargo and the target has no
Cargo.toml at its root; the supply-chain job will fail`) and changes nothing
else, no withholding and no selection. It names the parameter without
inferring a value for it.

**2026-12-10: choices of the implementation.** The design was silent on
each; none changes a requirement.

- The CI workflow template is unchanged. The planner renders the `external`
  and `none` jobs in place of the cargo job, as it renders an external
  `code` call, so under `cargo` the whole workflow is revision 39's apart
  from its revision and identity, and `ci-gate.sh` is the one template
  that changed.
- Under a post-merge push the `external` call also carries
  `needs: [preflight]`: the condition an external `code` call carries reads
  `needs.preflight.result` and is false on every pull request without it.
  Without a required queue the call has no `needs`, as section 3.3 shows.
- `none` keeps the cargo job's post-merge condition with its other job
  keys.
- On the adoption the base carries no policy, so `ci-gate.sh` writes no
  off line: nothing at the base says `none`.
- Like `ci.code`'s, the `external` workflow is covered by code-owner
  review, listed in the policy's local prerequisites, and refused when it
  is malformed; one that is missing, untracked or a link withholds.
- The plan lists `ci.supply_chain` among its effective parameters; the note
  of the entry above is the line `setup      note: <text>`, read from
  nothing but whether `Cargo.toml` exists, and is not in the plan identity.

## 6. Open for the owner

1. **A note for `cargo` on a tree with no `Cargo.toml`.** Closed by the owner
   on 2026-12-10 (section 5): the plan reports one line and changes nothing
   else. Kept as a numbered entry so later references stay stable.

## Verification

Each line is one command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows supply_chain_selection_
cargo test -p statecraft-home --locked --test setup_workflows a_tree_with_no_cargo_workspace_runs_the_other_revision_twenty_two_jobs
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_thirty_nine_project_upgrades_to_revision_forty
```
