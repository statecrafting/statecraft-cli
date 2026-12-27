---
id: "191-the-gate-takes-its-tools-from-the-base"
title: "Setup profile revision 49: a job that gives a verdict takes its tools and their configuration from the base or from a verified release, and a repository never supplies the engine that judges it"
status: approved
implementation: complete
created: "2026-12-23"
summary: >
  Amends specs 002, 029, 169 and 177. Revision 49 of the setup profile fixes
  where each judging tool and its configuration comes from: the base commit or
  a verified release, never the candidate. It judges before it runs anything of
  the candidate's, reads changed paths and spec front matter in one strict
  form, and asks for the owner's exception where a waiver covers more than
  manifests and lock files. On a person's machine the resolver and the hooks
  no longer run an engine that Git tracks in the repository. Spec 169's
  revision becomes 50. Every rule tightens a control.
amends:
  - "002-environment-lifecycle"
  - "029-one-resolved-judge"
  - "169-github-app-identities"
  - "177-unread-review-lands-first"
extends:
  # The templates, the revision and its line, the resolver, and their tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The hooks' embedding and the tests that install an engine.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "029-one-resolved-judge"
  - "119-signed-owner-exception"
  - "173-unread-review-blocks"
  - "177-unread-review-lands-first"
obligations:
  - id: "R-1"
    kind: requirement
    text: "In every judging job the engine is the pinned spec-spine release, accepted only with build provenance from that repository's release workflow at the pinned version's tag and from a commit on its main branch, or built by cargo from the published crate where no released binary exists for the runner. It is installed for the job, never restored from a cache, and refused where the candidate tracks or links a path under .bin; a pin below the base's is refused."
    anchor: "3-2-the-engine"
  - id: "R-2"
    kind: requirement
    text: "A Rust toolchain file is accepted only when it names one released channel, with components, targets and profile and nothing else; the legacy file is refused. The format check and the engine's fallback build read no cargo configuration and no toolchain file of the candidate but the one judged."
    anchor: "3-3-the-toolchain"
  - id: "R-3"
    kind: requirement
    text: "The secret scan, the workflow lint and the AI review read their configuration, their ignore list and Git attributes at the base commit, and refuse a Git that cannot read attributes there."
    anchor: "3-4-the-scanners-and-the-reviewer"
  - id: "R-4"
    kind: requirement
    text: "The governance job gives every verdict before a step that runs the candidate's code."
    anchor: "3-1-the-rule"
  - id: "R-5"
    kind: requirement
    text: "Changed paths are listed without rename detection and unquoted; a path Git still quotes asks for the owner's exception. A changed spec.md that is not a regular file with front matter in the plain form asks for the owner's exception as a ratification does, and the governance job refuses a spec, or a derived directory, that it reads otherwise than the engine compiled it."
    anchor: "3-5-one-reading"
  - id: "R-6"
    kind: requirement
    text: "Where a waiver is what lets the coupling check pass and the engine, asked again without it, refuses a path that is not a dependency manifest or a lock file, the owner's signed exception is required, on a pull request and in the merge queue. An answer that cannot be read counts as such a path."
    anchor: "3-6-a-waiver"
  - id: "R-7"
    kind: requirement
    text: "Outside a managed session, spec 029's candidates 4 and 5 are passed over, by name and unrun, when Git tracks the file in the repository or tracks any file, directory or link through which it is reached, in any letter case, or when Git cannot say; the launcher is not asked about such a repository. The delivered hooks apply the same rule."
    anchor: "3-7-on-a-workstation"
  - id: "R-8"
    kind: requirement
    text: "This is revision 49 of github-actions-rust, rendered by setup and adopted by an explicit upgrade; spec 169's additions are revision 50 and follow it."
    anchor: "3-8-the-revision"
  - id: "V-1"
    kind: verification
    text: "Each case plants a tool, a configuration, a path or a waiver in the candidate and shows that the rendered gate refuses it, does not run or honour it, or asks for the owner; the resolver and each of the four hooks never run an engine the repository tracks."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/gate.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
      - "crates/statecraft-home/src/spec_spine.rs"
---

# 191: The gate takes its tools from the base

## 1. Purpose

Revision 5 took the gate's own scripts from the base commit, so that a
candidate never judges itself. The scripts call tools, and the tools read
configuration. This spec gives those the same rule, and applies it to the
engine this product runs on a person's machine.

## 2. Territory

No unit is claimed. The change edits the profile's templates, the resolver and
the four delivered hooks under the `extends` edges above.

## 3. Behavior

### 3.1 The rule

A job that gives a verdict takes its tools and their configuration from the
base or from a verified release, treats the candidate's tree as data, and
gives every verdict before anything of the candidate's runs.

The per-commit step is therefore the last step of the governance job. The
`code` job runs the candidate's build and tests, as it must; it judges nothing
else, and no other job restores a cache.

### 3.2 The engine

1. The installer refuses a tracked or linked `.bin` before it runs anything
   there.
2. On a runner it takes spec-spine's released binary. The binary is accepted
   only with a build attestation from that repository's release workflow, for
   the pinned version's own tag and from a commit on its `main`. If one of
   these cannot be read, it is refused.
3. Where no released binary exists for the runner, `cargo install` builds the
   published crate, outside the candidate's tree.
4. Nothing caches the engine.
5. A pin below the base's is refused. A withdrawn release therefore has no
   route down; that would be its own change.

### 3.3 The toolchain

`rust-toolchain.toml` may name one released channel, `components`, `targets`
and `profile`. A `path`, any other key and a legacy `rust-toolchain` file are
refused. The supply-chain job judges the file before it runs cargo. The format
check runs from a directory that holds only the judged file, so that no alias
of the candidate's reaches it.

### 3.4 The scanners and the reviewer

The secret scan's configuration and ignore list, the workflow lint's
configuration, and the Git attributes that decide what a diff shows are read at
the base. A Git older than 2.41 ignores that setting without saying so, and is
refused. The reviewer is installed in a folder of its own for each run.

A provider's account limit, or any other 429, blocks the review and names the
reset time where the provider gives one. It is never a skip.

Spec 173 lets the owner's exception admit a review skipped as oversized or
transient. The job that records the exception now runs for those two on every
pull request; revision 48 asked for it and never started it. To re-run a
transient review while that job waits, cancel the run first.

### 3.5 One reading

A value the gate reads as text and the engine parses must read the same.

1. *Changed paths.* A move is a deletion and an addition, and a name outside
   ASCII is itself. A name Git still quotes asks for the owner.
2. *Front matter.* The plain form is: `---` as the first line, LF line ends,
   and each line at the margin a `key: value` with a plain key said once, a
   list item, a comment or blank. `status` and `implementation` hold one plain
   or double-quoted word. `ci-gate`, which has no engine, asks for the owner on
   any other form. The governance job compares its reading of every spec with
   the engine's, and refuses a difference whoever approves.
3. *The derived directory* is compared with the engine's own answer in the same
   way.

A repository whose checkout writes CRLF needs `spec.md text eol=lf` in
`.gitattributes` before it upgrades.

### 3.6 A waiver

Once coupling has passed, the gate asks the engine again with no waiver. The
paths it then refuses are the ones a waiver covers.

| The waiver covers | Needs |
|---|---|
| nothing; coupling passes without it | nobody |
| dependency manifests and lock files only: `Cargo.toml`, `Cargo.lock`, `package.json`, `package-lock.json`, `npm-shrinkwrap.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock`, `bun.lockb` | nobody, as before |
| any other path: product code, a workflow, a script, a spec, `spec-spine.toml` | the owner's signed exception |

In the merge queue the waiver is read again from the pull request, and the
exception recorded for its head is what admits it. The signature covers the
head and not the waiver's words: an edited reason needs no new signature, and a
new commit does. A person or an agent may still write the line. It no longer
takes effect alone.

`ci-gate` finds the recorded run by listing the runs at the head and reading
each run's own status. GitHub's status filter is not used: its index can leave
out a run that GitHub lists as completed, which blocked an entry that had its
record.

### 3.7 On a workstation

Spec 029 section 3.2's candidates 4 and 5 are files in the repository. A file
that arrived with the repository is the repository's word about its own judge.
Such a candidate is passed over, by name and unrun, and PATH is tried. An
engine that `make tools` or a build put there is untracked and works as
before. The operator's own `STATECRAFT_SPEC_SPINE` is used as given.

The launcher is not asked about a repository that supplies an engine, since
answering makes it run the file.

This does not cover a directory whose own `.git` was supplied with it, for
example by an archive: Git's answer is then the supplier's too.

### 3.8 The revision

Revision 49 follows 48. In spec 177, R-2 and section 3.1 read revision 50 for
spec 169's additions, following 49; so do spec 169's R-5 and section 3.5 rule
3. No other requirement of 169 changes. The rendered workflows
name `actions/checkout` 7.0.1 and `actions/upload-artifact` 7.0.2, by digest. A repository at an earlier revision
keeps its behaviour until its explicit upgrade, whose pull request is judged by
the gate it replaces.

## 4. Out of scope

- A runner that is kept between jobs. The rule needs a runner that is discarded
  after each one, which is the repository's own setting.
- Splitting the review into a job that reads and a job that posts.
- `deny.toml`, `.cargo/audit.toml`, `supply-chain/` and `sgconfig.yml`, which
  are still read from the candidate; policy isolation keeps the first three out
  of code changes.
- An edit of `spec-spine.toml` that no waiver covers.

## 5. Resolved decisions

**2026-12-23 (owner's decision): the plan is approved, and release 0.3.0 waits
for it.** Section 3.7 is in the same release.

**2026-12-23 (owner's decision): what a waiver needs.** The owner's exception
when it covers product code, workflows, scripts, specs or `spec-spine.toml`;
manifests, lock files and version bumps stay as they were.

**2026-12-23 (agents' choice, not an owner decision): any path not in section
3.6's list of manifests asks for the owner**, a document or a version field in
another file included. The owner's list names both sides and leaves such a path
between them; asking is the stricter reading.

## 6. Open for the owner

Nothing.

## Verification

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows gate_trust
cargo test -p statecraft-home --locked --test spec_spine_resolution
cargo test -p statecraft-home --locked --test harness_hooks
```
