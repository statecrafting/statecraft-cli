---
id: "090-candidate-references-with-the-workspace"
title: "A run's candidate references are deleted when its workspace is released, and at no other time"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends spec 084. A candidate reference is created once and, by spec 084
  section 3.4, never moved or deleted; section 4 there leaves pruning to a
  later change, and section 5 records what that costs: a run's attempt
  numbers live in the product home and its references in the target's Git
  directory, so after a reset home each build finds its reference already
  holding another commit and ends `not-built`. This spec keeps create-once
  and gives the references the life of the run's workspace: releasing the
  workspace deletes that run's candidate and building references, and
  nothing else ever deletes one.
amends:
  - "084-the-run-commits-the-candidate"
extends:
  # The release of a run's workspace deletes the run's references.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
depends_on:
  - "003-work-and-run-semantics"
  - "084-the-run-commits-the-candidate"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Releasing a run's workspace deletes every reference under refs/statecraft/candidates/<run-id>/ and refs/statecraft/building/<run-id>/ through the trusted Git, after the worktree is removed, and deletes no reference of any other run, one whose id has this run's id as a prefix included."
    anchor: "3-1-the-references-go-with-the-workspace"
  - id: "R-2"
    kind: requirement
    text: "A reference is deleted only if it still names the commit it named when the release listed it; a reference that cannot be deleted fails the release, naming every such reference, after every deletion was tried."
    anchor: "3-2-a-deletion-that-fails"
  - id: "I-1"
    kind: invariant
    text: "While a run's workspace exists no component moves, replaces or deletes one of its candidate references."
    anchor: "3-1-the-references-go-with-the-workspace"
  - id: "V-1"
    kind: verification
    text: "With two runs whose ids share a prefix, releasing one workspace removes that run's candidate and building references and leaves the other's; before the release a build of attempt 1 for the same run id ends not-built naming the reference, and after it the build ends committed; a reference whose deletion is blocked fails the release naming it, and the other references of the run are gone."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/workspace.rs"
      - "crates/statecraft-run/tests/candidate_build.rs"
---

# 090: A run's candidate references are deleted when its workspace is released

## 1. Purpose

Spec 084 names each attempt's candidate by a reference of its own,
`refs/statecraft/candidates/<run-id>/<attempt>`, created once. Its section
3.4 says nothing in the product moves or deletes it, and its section 4 leaves
pruning to a later change.

The references live in the target's Git directory. The record that numbers a
run's attempts lives in the product home. When the home is reset and the
repository is not, attempt numbers start again at 1, each build finds its
reference already holding another commit, and every build ends `not-built`
(spec 084 section 5, the second open item). Three things could give way: the
name, the create-once rule, or the reference.

The rule is what makes a recorded candidate mean something: a reference that
could be moved while a record names it could stop naming what the record
says. The name is what `accept` and delivery read. So the reference gives
way, and only when the thing it describes is gone.

## 2. Territory

The release of a run's workspace in `crates/statecraft-run/`. No verb, no
record shape and no other crate changes.

## 3. Behavior

### 3.1 The references go with the workspace

A run's workspace is the other thing that survives a reset home beside its
references, and a candidate is a commit of that workspace's content. They
share one life. When a run's workspace is released (spec 003's release),
after the worktree is removed, the release deletes every reference under

```
refs/statecraft/candidates/<run-id>/
refs/statecraft/building/<run-id>/
```

through the trusted Git of spec 084 section 3.2. The run id is matched as a
whole path component: releasing `107-x` deletes nothing of `107-xy`.

This is the only deletion. While the workspace exists, spec 084 section
3.4's rule holds as written there: the reference is created if it does not
exist and is never moved or replaced. This spec amends that section's words
"or deletes it" to this one case, and replaces the pruning bullet of its
section 4.

After a release, a run of the same id finds no reference and its first
attempt's build creates one.

### 3.2 A deletion that fails

Each reference is deleted only if it still names the commit it named when
the release listed it, so a reference created between the listing and the
deletion is left and reported. Every deletion is tried. If any failed, the
release fails and names each reference it could not delete, as a release
fails on any of its steps. The worktree is already gone by then; the
deletion can be run again by itself.

### 3.3 What this does not repair

Nothing here deletes a reference whose workspace still exists. A reset home
beside a kept workspace still finds the old references, and its build ends
`not-built`, naming the reference, as spec 084 section 3.5 says: the
operator releases the workspace, which is what a reset home leaves them to
do for the worktree in any case.

## 4. Out of scope

- A verb that releases a workspace. None exists; this spec binds the release
  whoever calls it.
- The private branch `statecraft/<run-id>/work`, which a release leaves and
  which keeps a run of the same id from being prepared again. That is spec
  003's.
- Expiring references by age or count.

## 5. Resolved decisions

**2026-12-04: the reference gives way, not the rule or the name.** Moving a
reference on a number collision would let a record name a candidate that is
no longer there. Numbering attempts from the references instead of the
record would make the Git directory an authority on a run's history. Deleting
with the workspace changes neither.

**2026-12-04: a failed deletion fails the release.** A release that reported
success while a reference stayed would leave the next run of that id ending
`not-built` with nothing to say why.

**2026-12-04: implementation.** `workspace::release` removes the worktree and
then calls `prune_references`, which is public so a failed deletion can be run
again by itself. A run's references are found by listing the two prefixes with
a trailing slash through `trusted_git`, so a run whose id only begins with
this one's is never listed. Each deletion names the commit the listing read,
and Git refuses it when the reference has moved. Nothing in the binary
releases a workspace yet, so this is exercised by the library's tests alone.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-run --test candidate_build releasing_a_workspace
cargo test -p statecraft-run --test candidate_build a_reference_the_release_cannot_delete
```
