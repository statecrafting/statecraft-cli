---
id: "211-version-answer"
title: "The program says which release it is"
status: approved
implementation: in-progress
created: "2026-12-30"
summary: >
  Amends spec 006. No verb states which release of statecraft-cli is installed,
  so a person, and the release's own installer step, can only compare files.
  This adds `version`, also spelled `--version`: the release version, the
  spec-spine version the build links and the commit a release was built from,
  in text and with --json. It reads nothing outside the program, so it needs no
  project and no home. A build that this project's release did not make says
  so instead of naming a commit.
amends:
  - "006-command-surface"
extends:
  # The verb, and the build script that fixes the commit.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "007-family-envelope"
  - "057-release-delivery"
obligations:
  - id: "R-1"
    kind: requirement
    text: "`version`, and `--version` as the first argument, answer with exit 0 and the same bytes: the version of the package, the version of spec-spine-core the build links, and the commit or its absence; in text, and with --json in the shared envelope."
    anchor: "3-1-the-answer"
  - id: "R-2"
    kind: requirement
    text: "The commit is the one a tag build of the repository statecrafting/statecraft-cli was made from, fixed when the program is built; every other build, a tag build of another repository among them, answers that it has none, and none is guessed from a checkout."
    anchor: "3-2-the-commit"
  - id: "I-1"
    kind: invariant
    text: "The verb opens no file, starts no process and uses no network, and answers the same with no HOME, an unreadable home and any working directory."
    anchor: "3-3-what-it-needs"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.4's table gives the result that row names."
    anchor: "3-4-scenarios"
    inputs:
      - "crates/statecraft-cli/src/commands.rs"
      - "crates/statecraft-cli/src/main.rs"
      - "crates/statecraft-home/src/producer.rs"
---

# 211: The program says which release it is

## 1. Purpose

`statecraft-cli --version` is refused as an unknown verb, and no other verb
states the release in a home that holds nothing. After an install, a person
cannot tell which release they have. The release workflow compares the installed
file with the archive's, which shows they are equal and not which version either
is.

## 2. Territory

The command tree in `crates/statecraft-cli/`. No unit is claimed. The change that
builds this adds the `extends` edge it needs, for the build script that fixes the
commit among them.

## 3. Behavior

### 3.1 The answer

A row joins spec 006 section 3.1's table:

| Command | Owning spec | What it does |
|---|---|---|
| `version` | `211` | The release version, the linked spec-spine version and the commit. Reads only what the build fixed. |

`--version` is a second spelling of it, taken only as the first argument, so an
option of that name after a verb stays that verb's. An operand after either is a
usage error, exit 3.

In text, one fact on a line:

```text
statecraft-cli 0.7.0
spec-spine-core 0.34.0
commit 0123456789abcdef0123456789abcdef01234567
```

With `--json`, the report's value has three members: `version`, `specSpine` and
`commit`, each a string, and `commit` is `null` where there is none. Spec 006
section 3.4 governs them: a member may be added, and none is removed or retyped
without a change to this spec.

`specSpine` is the linked library's version, from `Cargo.lock` at build time. The
command-line program a project pins is that project's, and may differ.

### 3.2 The commit

GitHub Actions gives a job its repository, its commit and whether a tag started
it. The build reads all three, and fixes the commit only where a tag started the
job and the repository is `statecrafting/statecraft-cli`. Someone who builds this
source in a repository of their own, on a tag of their own, has another commit,
and it is not printed as this project's. A dry-run tag counts, so the dry run
tests what the release will answer.

Every other build prints `commit none: not built by this project's release`. Its `version` is
the workspace's, which on `main` can equal a released one, and this line is what
tells the two apart. A local checkout's commit is not read: its tree may hold
changes no commit has, and the program would be rebuilt after every commit.

The answer is the program's own statement and proves nothing about the file.
Spec 057's provenance attestation does that, for the archive.

### 3.3 What it needs

Nothing: no project, no home, no `HOME`, no provider and no network. So it
answers on a new computer, and in the release's installer step, before anything
is set up.

### 3.4 Scenarios

| Case | Required result |
|---|---|
| `version` | Exit 0; the three lines |
| `--version` | The same bytes |
| Either with `--json` | The shared envelope, outcome and exit code for success, and the three members |
| Built from a tag of this repository, as section 3.2 has it | `commit` is that commit's 40 hex digits |
| Built from a tag of another repository | `commit` is `null`; the text says why |
| Any other build | `commit` is `null`; the text says why |
| `HOME` unset, or a home that cannot be read | The same answer |
| The working directory is no repository | The same answer |
| `version extra` | Usage error, exit 3 |
| `--version` after another verb | That verb's own argument, as before |

## 4. Out of scope

- The release workflow's installer step asking the installed program for its
  version. It is a workflow change, so it is the owner's, after this is built.
- Whether a newer release exists. The verb uses no network.
- The versions of the setup profile, the harness and a provider: `env plan`,
  `harness show` and `doctor` answer those.

## 5. Resolved decisions

**2026-12-31 (owner's decision): approved as drafted.** `version` and
`--version` state the release, the linked spec-spine version and the commit, and
a build that this project's release did not make names no commit.

**2026-12-31: built.** The rule of section 3.2 is one function in
`crates/statecraft-cli/src/release_commit.rs`, which the build script and the
tests both compile. A build that a tag of this repository started and that is
given no commit fails: its program would deny being the release it is. The
tests are in `crates/statecraft-cli/tests/version.rs`.

## Verification

The change that builds this names its tests here.

```verify:cli
cargo test -p statecraft-cli --locked --test version
```
