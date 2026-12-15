---
id: "157-test-git-is-hermetic"
title: "A test that makes its own Git repository clears the inherited Git location variables, so it never acts on the repository it runs in"
status: approved
implementation: complete
created: "2026-12-12"
summary: >
  Amends spec 004. A run attempt's child is given GIT_DIR, GIT_COMMON_DIR,
  GIT_WORK_TREE, GIT_OBJECT_DIRECTORY and GIT_ALTERNATE_OBJECT_DIRECTORIES,
  as spec 004 section 3 rule 3 requires, and every program it runs inherits
  them. The test helpers that git init a temporary directory inherit them
  too, so their git init and git config act on the attempt's repository:
  inside the confinement they fail (loop run on 130, 2026-12-12), and
  outside it they rewrite the repository's configuration (measured the same
  day). This spec requires test code to obtain git only through one
  constructor per crate that removes those five and GIT_INDEX_FILE, which
  Git sets for a hook, and a check that refuses any other git command in
  test code.
amends:
  - "004-execution-adapter"
extends:
  # Section 2: the constructors, the routed test sources and the check
  # (part 1 of section 5 for the first four crates, part 2 for statecraft-cli).
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-acceptance/" }, nature: additive }
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "004-execution-adapter"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Test code obtains a git command only through one test-support constructor per crate, which removes GIT_DIR, GIT_COMMON_DIR, GIT_WORK_TREE, GIT_INDEX_FILE, GIT_OBJECT_DIRECTORY and GIT_ALTERNATE_OBJECT_DIRECTORIES from the command's environment before any setting the caller adds."
    anchor: "3-1-the-variables-removed-in-one-place"
  - id: "R-2"
    kind: requirement
    text: "A workspace test reads every test source and every test module and refuses any Command::new(\"git\") outside a crate's constructor, naming the file and line, so a new test cannot reintroduce the defect."
    anchor: "3-2-the-check"
  - id: "R-3"
    kind: requirement
    text: "The product's own launch and acceptance environments are unchanged."
    anchor: "3-3-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "The check passes on the workspace and refuses a sample without the removal; with the six variables set to a scratch repository, the tests of the crates whose test git is routed leave that repository's configuration, HEAD and references unchanged. Whether those tests pass in that environment is not claimed: the product's own git calls inherit the variables (section 3.3)."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/tests/ratification.rs"
      - "crates/statecraft-cli/src/launch.rs"
---

# 157: A test that makes its own Git repository is hermetic

## 1. Purpose

Spec 004 section 3, rule 3, names the attempt's object directory to the
child's Git, and the launch does it with five variables: `GIT_DIR` (the
workspace's worktree administrative directory), `GIT_COMMON_DIR` (the
target's `.git`), `GIT_WORK_TREE`, `GIT_OBJECT_DIRECTORY` and
`GIT_ALTERNATE_OBJECT_DIRECTORIES` (`crates/statecraft-cli/src/launch.rs`).
Every program the child starts inherits them, and that is the intent: they
are how the child's commits land in its own object directory and its own
reference directory, without a grant on the shared store. The product side
keeps them; this spec changes only the tests.

The workspace's tests also start Git: 83 test sources in five crates make a
repository in a temporary directory with `git init` and then run `git
config`, `git add` and `git commit` in it. With the five variables
inherited, those commands do not act on the temporary directory. `git
init` reinitializes the repository `GIT_DIR` names and writes the common
directory's `config`.

Measured on 2026-12-12:

- Loop run `loop-1797092046-99536` on spec 130: the agent ran `make verify
  SPEC=130` inside its attempt, and every test in
  `crates/statecraft-run/tests/ratification.rs` failed at `git init` with
  `could not lock config file <the target>/.git/config: Operation not
  permitted`. The confinement denied the write, as rule 3
  requires. The agent could not verify its own work.
- The same test file, run outside the confinement with the variables set to
  a worktree of this repository, wrote `core.worktree` and a `[user]`
  section into the repository's `.git/config`. That would redirect the
  operator's checkout and put the wrong author on their commits. Both
  entries were removed by hand.

`accept` sets only the object-directory pair and removes it before the
suite runs (`crates/statecraft-cli/src/accept.rs`), so acceptance is not
affected. A developer running the tests inside a Git hook, where Git sets
`GIT_DIR`, is affected in the same way as the attempt.

## 2. Territory

This spec establishes no file. The implementing change edits test sources
in `statecraft-acceptance`, `statecraft-adapter`, `statecraft-cli`,
`statecraft-home` and `statecraft-run`, and adds one check test, declaring
an additive `extends` edge on each of those crates; a draft declares none.

## 3. Behavior

### 3.1 The variables removed, in one place

Each crate whose tests run Git has one test-support constructor that
returns a `git` command with `GIT_DIR`, `GIT_COMMON_DIR`, `GIT_WORK_TREE`,
`GIT_INDEX_FILE`, `GIT_OBJECT_DIRECTORY` and
`GIT_ALTERNATE_OBJECT_DIRECTORIES` removed. Every test obtains Git through
it. A test that deliberately runs Git against a named repository through
these variables sets them on the command the constructor returned, so the
removal always comes first. The launch sets five of the six; the sixth,
`GIT_INDEX_FILE`, is set by Git itself for a hook and by a caller that
stages into another index, and it redirects a test's `git add` the same
way, so the constructor removes it too. Eighty-three hand edits that each must stay
right are replaced by one place per crate and the check of section 3.2.

### 3.2 The check

One test reads every `.rs` file under each crate's `tests/` directory and
every `#[cfg(test)]` module, and refuses any `Command::new("git")` that is
not the body of its crate's constructor. Its message names the file and the
line. A new test therefore cannot build Git any other way.

### 3.3 What does not change

The launch's five variables, the acceptance environment, the product's own
`git` invocations (`trusted_git`), and every assertion of every test.

## 4. Out of scope

- Whether the launch should name the attempt's repository to the child by
  variables at all, rather than through the workspace's `.git` file and the
  object variables only. That is a spec 004 decision with its own
  measurements.

## 5. Resolved decisions

**2026-12-13 (owner's decision): the test side.** Former section 6 item 1.
The owner took the recommendation: the product keeps the launch variables
spec 004 rule 3 is built on, and the tests become correct in every
environment that sets them, a Git hook included.

**2026-12-13 (owner's decision): two pull requests.** Former section 6
item 2. The owner took the recommendation: the check and the constructors of
`statecraft-run`, `statecraft-home`, `statecraft-adapter` and
`statecraft-acceptance` first, then `statecraft-cli`'s sources, with the
check made required in the second.

**2026-12-14 (owner's decision): V-1 is narrowed to what the tests
control.** Measured while building part 1 (#758): with the six variables
set to a scratch repository, the scratch repository's configuration, HEAD
and references were unchanged, and 260 tests failed (259 in
`statecraft-home`, 1 in `statecraft-run`). Every failure was in the
product's own git calls, which section 3.3 keeps unchanged and which
inherit the variables; none was in a test's own git. V-1 as first written
required those tests to pass, which section 3.3 rules out. The owner took
the recommendation: V-1 asks that test code never write the scratch
repository, and claims nothing about the tests passing there.

## 6. Open for the owner

1. **Test side or launch side.** Closed by the owner on
   2026-12-13 (section 5). Recommendation: the test side, this spec;
   consequence: the product keeps the variables spec 004 rule 3 is built
   on, and the tests become correct in every environment that sets them, a
   Git hook included. The alternative, dropping `GIT_DIR`, `GIT_COMMON_DIR`
   and `GIT_WORK_TREE` from the launch, would still leave
   `GIT_OBJECT_DIRECTORY` sending a test repository's objects into the
   attempt's object directory.
2. **Size.** Closed by the owner on
   2026-12-13 (section 5). Recommendation: one pull request for the check and the
   helpers of `statecraft-run`, `statecraft-home`, `statecraft-adapter` and
   `statecraft-acceptance`, and a second for `statecraft-cli`'s 52 sources,
   with the check made required in the second; consequence: each stays
   near 1,000 changed lines.

## Verification

The check passes on the workspace and refuses a sample without the removal;
with the variables set to a scratch repository, the routed crates' tests
leave its configuration, HEAD and references unchanged (section 5,
2026-12-14).

Each line is one command. The first is the check of section 3.2 with its
samples, the second the tests of the five crates whose test git is routed
(section 5). The scratch-repository run is by hand: set
`GIT_DIR`, `GIT_COMMON_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`,
`GIT_OBJECT_DIRECTORY` and `GIT_ALTERNATE_OBJECT_DIRECTORIES` to a scratch
repository made for the purpose, never a real one, run the second line, and
compare the scratch repository's `.git/config`, HEAD and references before
and after.

```verify:cli
cargo test -p statecraft-run --locked --test test_git_is_hermetic
cargo test -p statecraft-run -p statecraft-home -p statecraft-adapter -p statecraft-acceptance -p statecraft-cli --locked
```
