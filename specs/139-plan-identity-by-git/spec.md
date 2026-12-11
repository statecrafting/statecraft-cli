---
id: "139-plan-identity-by-git"
title: "The consented initialization plan binds a git target by its index and status, and reads no ignored path the plan does not itself read or write"
status: approved
implementation: in-progress
created: "2026-12-10"
summary: >
  Amends spec 033. A plan made with an explicit --spine request binds the
  observed target, and today that observation reads the bytes of every file
  under the target except a fixed top-level skip list: untracked trees,
  ignored trees, nested worktrees and their dependency installs included.
  On a target with 28 GB of ignored agent worktrees each of plan and apply
  took over five minutes. In a git work tree the identity now binds HEAD,
  the index entries git already holds, the content of each tracked file git
  reports changed, each untracked file that is not ignored, and always every
  path the plan itself reads or writes. An ignored path outside that set is
  never read, so changing one between plan and apply changes nothing; an
  untracked file that is not ignored still refuses the apply when it changes.
  A target that is not a git work tree keeps the walk, with nested
  repositories and dependency installs no longer descended.
amends:
  - "033-consented-spine-pin"
depends_on:
  - "002-environment-lifecycle"
  - "018-governed-bootstrap-inputs"
  - "033-consented-spine-pin"
extends:
  # The observed target of the consented plan identity (`pin_git`, the walk
  # of `pin_tree`, the `own` member) and the list of prerequisite paths.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # `TargetProbe::git_program`: the git the target probe runs, which the
  # planner runs too. `is_git_work_tree` is unchanged.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # The binary's cases in `tests/consented_spine_pin.rs`.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "When the target is a git work tree, the observed-target member of the consented plan identity holds HEAD's commit id or absent, every index entry under the target as path, mode, object id and stage read from git without reading file content, a state for each path git status reports changed or untracked-and-not-ignored under the target, and nothing else from the tree walk."
    anchor: "3-1-a-git-work-tree"
  - id: "R-2"
    kind: requirement
    text: "The state of a reported path is the SHA-256 of a regular file's bytes, link and its target for a symbolic link, absent, directory, nested-repository for a directory git lists as an untracked repository, or special-file; a nested repository and a submodule's work tree are never descended."
    anchor: "3-2-the-state-of-a-path"
  - id: "R-3"
    kind: requirement
    text: "Every path the plan reads or writes is observed by content and bound whatever git says of it, tracked, untracked or ignored: each managed write and withheld path, spec-spine.toml, the manifest, the managed ignore file, the root instructions, each prerequisite path the profile observes and the setup input when it lies under the target."
    anchor: "3-3-paths-the-plan-reads-or-writes"
  - id: "I-1"
    kind: invariant
    text: "No ignored path outside the plan's own set is opened or read, so creating, changing or removing one between plan and apply leaves the identity unchanged; creating, changing or removing an untracked path that is not ignored, or editing, staging or deleting a tracked one, changes it and the apply refuses before any target write."
    anchor: "3-4-what-changes-the-identity"
  - id: "R-4"
    kind: requirement
    text: "git is run with --no-optional-locks and core.fsmonitor disabled, writes nothing, and a git read that fails or prints what the planner cannot parse refuses the plan, exit 2, naming the command; it never falls back to the walk."
    anchor: "3-5-how-git-is-read"
  - id: "R-5"
    kind: requirement
    text: "A target that is not a git work tree keeps the walk of spec 033, which additionally does not descend a directory holding a .git entry at any depth (bound as nested-repository), .claude/worktrees, or a node_modules directory at any depth, beside the existing .git, .bin, .tooling, top-level target and .statecraft/state."
    anchor: "3-6-a-target-that-is-not-a-git-work-tree"
  - id: "V-1"
    kind: verification
    text: "In a git target the identity is unchanged by an ignored file created, edited or removed and by a large ignored tree, which is not opened; it changes for an untracked non-ignored file created, edited or removed, a tracked file edited, staged or deleted, a new commit, and an ignored path the plan reads or writes; an untracked nested repository is bound by path only; a failing git refuses; a non-git target skips nested repositories and node_modules at any depth and still binds every other file."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/flow.rs"
      - "crates/statecraft-home/tests/consented_spine_pin.rs"
---

# 139: The consented initialization plan binds a git target by its index and status

## 1. Purpose

Spec 033 section 3.2 makes the consented plan identity bind "observed target
bytes". The planner meets that with `pin_tree` in
`crates/statecraft-home/src/flow.rs`: it walks the target, skips `.git`,
`.bin`, `.tooling`, `target` and `node_modules` at the top level and the
declared state directory, and reads and digests every other file. `init plan`
computes it once and `init apply` twice (once to plan, once to revalidate
before effects).

Issue #659 measured the cost on a repository holding about 28 GB of ignored
agent worktrees under `.claude/worktrees/`, each with its own
`node_modules`: over five minutes for the plan and as long again for the
apply, with the time in `std::fs::read` and the resident set near 1 GB. It
also states the second defect: an editor swap file or a build artifact
written between plan and apply changes the identity and refuses the apply,
although the plan neither reads nor writes it.

What the plan depends on is the repository's content as git records it plus
the paths the plan touches. This spec binds exactly that.

## 2. Territory

No file is claimed. The change is to `pin_tree` and `pin_identity` in
`crates/statecraft-home/src/flow.rs` (spec 002's directory unit) and to the
tests under `crates/statecraft-home/tests/`. The work-tree test already used,
`TargetProbe::is_git_work_tree` of `crates/statecraft-environment/`, is
unchanged. The implementing change declares its additive `extends` edge; a
draft declares none.

Only the `target` member of the identity changes. Every other member spec
033 section 3.2 lists (the request, configuration digest, judge, producer,
setup input, effective parameters, manifest, home observations, ordered
actions) is bound as today. Spec 018 section 3.5 item 5, "every target file
observation used by reconciliation", is section 3.3 below and is not changed.

## 3. Behavior

### 3.1 A git work tree

When `TargetProbe::is_git_work_tree` holds for the canonical target, the
observed target is these four members and nothing else:

| Member | Holds |
|---|---|
| `head` | HEAD's commit id, or `absent` on an unborn branch. |
| `index` | Each index entry under the target: path, mode, object id and stage, as `git ls-files --stage -z` prints them. No file content is read to produce it. |
| `changed` | Each path under the target that `git status` reports as changed against the index or against HEAD, with its state (section 3.2). |
| `untracked` | Each path under the target that `git status` reports untracked and not ignored, with its state. |

Paths are relative to the target and kept as the bytes git prints, sorted
bytewise. When the target is a subdirectory of a work tree, only entries
under it are bound; `head` is the work tree's.

A tracked file git reports unchanged is bound by its index entry alone. Its
bytes are not read: the object id already names them, and git reports the
file changed if they differ.

### 3.2 The state of a path

A path in `changed` or `untracked` carries one state, observed without
following a link:

- a regular file: the SHA-256 of its bytes;
- a symbolic link: `link:` and the link's target text;
- a path that no longer exists (a tracked file deleted): `absent`;
- a directory where git expects a file: `directory`;
- a directory git lists as an untracked repository (a nested clone or
  worktree, which git prints as one entry ending `/`): `nested-repository`;
- anything else: `special-file`.

A nested repository is never descended, and neither is a submodule's work
tree: a submodule is bound by its index entry (mode `160000` and its commit)
and, when git reports it changed, by the state git prints for it.

### 3.3 Paths the plan reads or writes

Whatever git says of it, every path the plan reads or writes is observed by
content as `observe` observes it today, and bound in its own member, `own`:

- each managed write and each withheld path of the setup profile;
- `spec-spine.toml`, whose original bytes the pin move edits;
- the manifest, `.statecraft/environment.json`;
- the managed ignore file, `.gitignore`;
- the root instructions, `AGENTS.md`;
- each path a profile prerequisite observes (for example `deny.toml`);
- the setup input, when its canonical path lies under the target.

An ignored path in this set is read and bound like any other: the plan
depends on it. The declared state directory and the manifest lock under it
are never bound, whatever git reports, because taking the lock creates them.

### 3.4 What changes the identity

Between plan and apply, the apply refuses before any target write (spec 033
section 3.3) after any of these: a new commit or a moved HEAD; a file
staged, unstaged, edited or deleted; an untracked path that is not ignored
created, edited or removed; a change to any path of section 3.3; a change to
which paths are ignored that makes a path untracked-and-not-ignored or
stops it being so.

An ignored path outside section 3.3, created, edited or removed, changes
nothing, and it is never opened. A build in `target/`, an editor swap file
the user ignores, a dependency install, and an agent worktree under an
ignored directory are all outside the identity.

### 3.5 How git is read

The planner runs the git the target probe resolves, in the canonical target,
as:

```text
git --no-optional-locks -c core.fsmonitor=false rev-parse --verify --quiet HEAD
git --no-optional-locks -c core.fsmonitor=false rev-parse --show-prefix
git --no-optional-locks -c core.fsmonitor=false ls-files --stage -z -- .
git --no-optional-locks -c core.fsmonitor=false status --porcelain=v2 -z --untracked-files=all --ignore-submodules=none -- .
```

The pathspec `.` limits both listings to the target. `ls-files` prints
paths relative to the target already; `status --porcelain=v2` prints them
relative to the work tree's top level, so the planner removes the prefix
`rev-parse --show-prefix` printed (empty when the target is the top level)
from each, and refuses an entry that does not begin with it.

`--no-optional-locks` keeps `status` from refreshing the index, so the read
writes nothing in the repository. Disabling `core.fsmonitor` keeps a
configured monitor command from running inside the plan. git decides what
is ignored from its standard sources (`.gitignore` files, `.git/info/exclude`
and `core.excludesFile`), as `status` does.

The one expected nonzero exit is `rev-parse --verify --quiet HEAD`
exiting 1 with no output, which is an unborn branch and binds `head` as
`absent`. Any other git command that exits nonzero, or a record the planner
cannot parse, refuses the plan with exit 2, naming the command and its exit code.
The planner never falls back to the walk for a git work tree: a target git
cannot describe is not one the plan can bind by git, and silently binding it
another way would let plan and apply use different rules.

### 3.6 A target that is not a git work tree

The walk of `pin_tree` stays, reading and digesting each file, and its skip
list grows. It does not descend, and binds by name only:

- a directory holding a `.git` entry, file or directory, at any depth, bound
  as `nested-repository`;
- `.claude/worktrees`, where agent harnesses keep whole checkouts;
- a `node_modules` directory at any depth, which is a dependency install and
  never authored.

The existing skips stay: `.git`, `.bin`, `.tooling` and `target` at the top
level, and the declared state directory. `target` stays top-level only,
because a directory of that name deeper in a tree can be authored. Section
3.3's paths are bound in `own` here too.

## 4. Out of scope

- The ordinary setup plan identity without `--spine` (spec 018 section 3.5),
  which already binds only the files reconciliation observes.
- Ignored content the project wants governed. An ignored file is by the
  project's own declaration not repository content.
- Making git a requirement. A target that is not a work tree keeps a walk.
- The registered path a scratch clone receives (issue #659's first
  consequence), which this spec makes unnecessary rather than changes.

## 5. Resolved decisions

**2026-12-10 (owner's decision): bind the target by git, not by reading
every file.** Issue #659's direction. In a git work tree the identity binds
HEAD, the index entries, the content of each tracked file git reports
modified, each untracked file that is not ignored, and every path the plan
reads or writes; ignored paths are never read. A target that is not a git
work tree keeps the walk, with the skip list extended. The owner confirmed
the recommendation in session on 2026-12-10.

**2026-12-10: an untracked file that is not ignored is bound by content.**
It is what `git add -A` would commit, so it can be the next commit's content;
the cost of an unrelated one refusing an apply is a replan, and the project
removes it by ignoring it.

**2026-12-10: no fallback for a git work tree.** A fallback would make a
failing `git` slow rather than refused, and plan and apply could bind by
different rules without saying so.

**2026-12-10: git's standard ignore sources, including the user's.**
`core.excludesFile` is host configuration, and plan and apply run on the
same host; a change to it that moves a path in or out of `untracked` changes
the identity and refuses, which fails closed.

**2026-12-10: choices of the implementation.** The design was silent on
each; none changes a requirement. The probe names its git through a new
`TargetProbe::git_program` (default `git`), which is how the planner runs
"the git the target probe resolves". A path that is not UTF-8 is bound as
its byte values. A changed submodule's state is `submodule:` with the `<XY>`
and `<sub>` fields git printed. A rename's source is bound as a changed path
when it is under the target. A path under the state directory is left out of
`changed` and `untracked`; `index` stays as git prints it. `own` also holds
the written, withheld, kept and retired paths of the governance and adapter
plan and a customized file's intended copy. In the walk, `.claude/worktrees`
and a `node_modules` are bound as `directory`. A file that cannot be read
where its content is bound refuses the plan, as the walk already did.

## 6. Open for the owner

None.

## Verification

Each line is one command; the tests are written by the implementation, in
throwaway git repositories made inside each test.

```verify:cli
cargo test -p statecraft-home --locked --test consented_spine_pin plan_identity_by_git_
cargo test -p statecraft-home --locked --test consented_spine_pin plan_identity_by_walk_
cargo test -p statecraft-home --locked --test consented_spine_pin
cargo test -p statecraft-cli --locked --test consented_spine_pin
```
