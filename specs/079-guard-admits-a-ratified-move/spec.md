---
id: "079-guard-admits-a-ratified-move"
title: "Setup profile revision 32: the policy-isolation guard admits the territory of a ratified spec that names the policy file"
status: approved
implementation: complete
created: "2026-12-02"
summary: >
  Amends spec 044 section 3.3 and spec 002's setup profile. A dependency move
  whose crate asserts the moved pin in a test, or carries the dependency's
  version in an identity, cannot be split: the policy files alone fail the
  build, the source alone fails the same test, and the guard refuses them
  together. Revision 32 adds one class: paths inside the territory of a spec
  that was approved and unimplemented at the merge base and that names the
  changed policy file. The owner's ratification of that spec is the review
  the guard exists to protect.
amends:
  - "002-environment-lifecycle"
  - "044-supply-chain-profile"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "044-supply-chain-profile"
  - "072-self-pin-and-owning-spec"
  - "077-guard-reads-derived-dir"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A path is of class territory when it lies in a unit that a ratified move names, and the guard ignores it as it ignores the owning spec."
    anchor: "3-1-the-ratified-move"
  - id: "R-2"
    kind: requirement
    text: "A ratified move is a spec.md that, at the merge base, has status approved, has an implementation other than complete, and names in its front matter, quoted, a policy path this change changes; nothing at the head can make one."
    anchor: "3-2-what-is-read-and-from-where"
  - id: "R-3"
    kind: requirement
    text: "The units are the directory and file paths of that front matter's extends and establishes entries at the merge base; a policy path is never of class territory."
    anchor: "3-3-the-units"
  - id: "R-4"
    kind: requirement
    text: "The report names each ratified move and the paths it admitted; with no ratified move the guard's answer for every change is revision 31's."
    anchor: "3-4-the-report-and-what-does-not-change"
---

# 079: Setup profile revision 32: the policy-isolation guard admits the territory of a ratified spec that names the policy file

## 1. Purpose

The policy-isolation guard (spec 044 section 3.3) keeps a change to a policy
file apart from every other change, so that a dependency decision is reviewed
on its own. Revision 28 admits the owning `spec.md` beside it.

Some dependency moves cannot be made apart from source. Spec 075 moved the
envelope to `action-gate-core` 0.3.1. The crate's closure test asserts the
exact pin, and its detector identity carries the version. The policy files
alone failed the build's tests; the source alone failed the same test under
the old pin; together the guard refused them, with three policy paths and
three others, one of them the spec. The guard has no exception path, and the
change merged on 2026-12-02 only by the owner bypassing the required check.

The decision the guard protects had already been made in that case: the owner
ratified spec 075, which states the pin and the closure, before any code
changed. This spec lets the guard see that.

## 2. Territory

`crates/statecraft-home/` (spec 002's, extended): the profile's guard
template, the profile revision, and their tests. This repository's rendered
guard changes only when it adopts revision 32, which is its own change.

## 3. Behavior

### 3.1 The ratified move

One class is added, `territory`, tried after `spec` and before `other`. A
path of this class is ignored, as the owning spec is. A change that holds
policy paths, the ratified move's `spec.md`, paths of its territory and
generated paths is therefore one pull request.

### 3.2 What is read, and from where

A ratified move is a `spec.md` whose content **at the merge base**:

1. has `status: approved` in its front matter;
2. has an `implementation` other than `complete`;
3. names, quoted, in its front matter a policy path that this change changes,
   which is revision 28's test for an owning spec.

All three are read at the merge base and never at the head. A pull request
therefore cannot ratify, reopen or widen the spec that admits its own paths:
a spec drafted, approved or edited in the change is not a ratified move for
that change. Once the implementation is `complete` on the base, the spec
admits nothing further.

### 3.3 The units

The territory is the set of units in that front matter's `extends` and
`establishes` entries at the merge base: every path under a `directory`
unit's path, and the path of a `file` unit. The comparison is a literal
prefix or a literal equality. A unit path that is empty, absolute, has a
`..` segment or is `.` admits nothing.

A policy path is classed as policy before this class is tried and is never
territory. Paths outside the units stay `other`, so a ratified move does not
carry an unrelated change.

### 3.4 The report, and what does not change

When a ratified move admitted at least one path, the guard's report names the
spec and lists those paths, on the passing run as well as the refusing one.

Every other class, the order of the existing classes, the exits, the
merge-base comparison and the derived directory of revision 31 are unchanged.
With no ratified move, the guard's answer for every change is revision 31's.
The guard still never fetches.

### 3.5 The revision

Profile `github-actions-rust` revision 32 is revision 31 with this guard. A
project at revision 31 upgrades by the profile's existing path; only
`scripts/statecraft/guard-policy-files.sh` changes.

## 4. Out of scope

- An owner exception route for the guard. This spec removes one cause of
  needing it and adds none.
- Tests and identities that restate a pin as a literal. Asserting agreement
  with the manifest instead would shrink what a move drags; it is a separate
  change to each crate that does it.
- Spec 075 itself, which is merged. Its front matter does not quote a policy
  path, so it would not have been a ratified move under this spec; a spec
  that plans such a move names the files it will change.
- Adopting revision 32 anywhere.

## 5. Resolved decisions

**2026-12-02: ratification is the review.** The guard isolates a policy
change so that it is decided on its own. An approved spec that names the file
and states the move is that decision, made by the owner before the code, and
recorded. Admitting its territory keeps the guard's purpose and drops a
refusal that only a bypass could answer.

**2026-12-02: everything is read at the merge base.** The same reason as
spec 077: what widens the guard's tolerance must already be on the protected
branch, where a pull request cannot write it.

**2026-12-02: the grant ends with the implementation.** A spec whose work is
complete has nothing left to move. Without this, any later change in a crate
could ride beside a policy change because some long-finished spec once named
that file.

**2026-12-02: units, not the whole change.** The alternative of ignoring
every path once a ratified move exists would let an unrelated change travel
with a dependency decision, which is the case the guard is for.

**2026-12-02: ratification.** This pull request flips the spec from
`draft` to `approved`. The flip takes effect only through the owner's
approval of the `review-exception` environment on this pull request's run,
which the gate enforces and which is the ratification of record.
This entry records that mechanism; it is not itself evidence of the
approval.

**2026-12-02: choices made in the implementation, which the text left
open.** Every `spec.md` the merge base holds is read, whether or not the
change touches it, and only when the change holds a policy path. `status`
and `implementation` are top-level lines of the front matter, bare or
quoted; a key written twice with values that disagree is no ratified move.
An absent or empty `implementation` is none either: the contract reads it on
a ratified spec as settled. `in-progress`, `n-a` and `deferred` are other
than `complete`, as written. A unit is an entry of `extends` or
`establishes`, written on one line or as a block, that holds exactly one
`kind`, `directory` or `file`, and exactly one quoted `path`; any other
entry, and a path with a backslash or a tab, admits nothing. A directory
path is compared with one `/` at its end. A path git prints quoted is
matched by its directory prefix as printed and never equals a file unit. The
report keeps revision 31's summary line and adds, only when a path was
admitted, a second line with the count and one list per ratified move; a
path in the units of two moves is listed under each and counted once.
Revision 31 is rebuilt in the tests from the guard captured byte for byte
from main at ebbf2997, under `tests/support/profile-r31/`, and section 3.4
is tested by comparing the two guards' exit and whole report on one history.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --test setup_workflows the_policy_guard
cargo test -p statecraft-home --test setup_upgrade a_revision_thirty_one_project_upgrades_to_revision_thirty_two
```
