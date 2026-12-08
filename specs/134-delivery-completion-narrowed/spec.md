---
id: "134-delivery-completion-narrowed"
title: "Setup profile revision 39: under the completion policy delivery, only a candidate with the shape of land open's completion commit moves a spec to complete without the owner exception"
status: approved
implementation: complete
created: "2026-12-08"
summary: >
  Amends specs 002, 085 and 133. Spec 133 made a move of a spec to complete
  need the owner exception under the completion policy owner, and switched
  the rule off under delivery so that land open's completion commit was not
  refused. This repository commits delivery, so the rule was off here, and a
  hand-made flip passed with no exception. The owner decided on 2026-12-08
  to narrow the rule: under delivery only the completion commit land open
  makes is exempt. Revision 39 has ci-gate read the candidate's commits and
  ask nothing only for the shape spec 085 section 3.4 fixes; every other
  move to complete needs the owner exception and the owner's signature, as
  under owner. The gate proves a shape and not who made the commit: a
  hand-made commit of that shape still passes, which section 3.6 states and
  a delivery record signed by a host key is meant to close.
amends:
  - "002-environment-lifecycle"
  - "085-delivery-completes-the-spec"
  - "133-mechanical-completion-rule"
amends_verification:
  - "133-mechanical-completion-rule"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "001-boundaries-and-authority"
  - "002-environment-lifecycle"
  - "082-judges-and-decision"
  - "085-delivery-completes-the-spec"
  - "087-rework-after-failed-delivery"
  - "119-signed-owner-exception"
  - "133-mechanical-completion-rule"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Where the completion policy at the base is delivery, a move of a spec to complete requires the owner exception, and so the owner's signature, on a pull request and in the merge queue exactly as spec 133 requires it under owner, unless the candidate is established as the completion shape of R-2; on a push it is reported."
    anchor: "3-1-the-rule-under-delivery"
  - id: "R-2"
    kind: requirement
    text: "The completion shape, read from the commits: the head has exactly one parent, which is not the fork point; the head changes exactly one specs/<id>/spec.md, in exactly one line, which is the one implementation line of its front matter and becomes implementation: complete, and otherwise only paths under the derived directory spec-spine.toml declares at the fork point; the head's message is statecraft: <id> implementation complete; the spec is approved and pending or in-progress at the fork point; and no spec.md's status or implementation differs between the fork point and the head's parent."
    anchor: "3-2-the-completion-shape"
  - id: "R-3"
    kind: requirement
    text: "On a pull request the shape also requires the body, read from the runner's event record and never printed, to carry a line that is exactly Statecraft-Completion: delivery, one word, commit and the head commit."
    anchor: "3-3-the-line-in-the-body"
  - id: "R-4"
    kind: requirement
    text: "In the merge queue the gate asks nothing for a move to complete under delivery only when the ci-gate recorded for the entry's pull request passed at its head with the owner exception skipped, the group's two trees show exactly one spec moved from approved and pending or in-progress to complete and no other status or implementation changed, and the pull request has at least two commits whose head, read through the API, has one parent, land open's message for that spec, and changes only that spec.md by one added and one removed line and paths under the derived directory; otherwise it requires the recorded owner exception."
    anchor: "3-4-the-merge-queue"
  - id: "I-1"
    kind: invariant
    text: "Whatever the gate cannot establish requires the owner exception: an unreadable derived directory, a missing event record, a record or a commit the API does not return, and a file list it cannot read whole each leave the move needing the owner; nothing is read from the candidate to decide the policy or the derived directory."
    anchor: "3-5-what-fails-closed"
  - id: "R-5"
    kind: requirement
    text: "The governance job's completion output is true for a move to complete under delivery that is not the shape and false for one that is, by the same test, so the review-exception job runs for exactly the pull requests the gate requires it of."
    anchor: "3-7-the-workflow-the-plan-and-the-upgrade"
  - id: "R-6"
    kind: requirement
    text: "Every plan carries a revision 39 line among its obligations; a revision 38 project upgrades in one ordinary plan in which ci-gate.sh and the CI workflow are the only templates that change beyond the revision and identity they name; a recorded governance.owner_signers is kept; no required remote check and no branch-protection authority changes."
    anchor: "3-7-the-workflow-the-plan-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "Under delivery at the base the rendered gate passes the completion shape with no exception and reads no comment, under the default and a declared derived directory, from pending and from in-progress; it blocks, and passes once the exception is approved and signed, a bare flip, a flip beside other work, a shard outside the declared directory, an unreadable derived directory, another message, a message with a body, prose edited with the line, the line in another spelling, a spec not pending at the base, a lifecycle moved under the head, two specs, a merge as the head, and the shape with no event record, a hand-written body, a line naming another commit, the owner line and the line inside other text; the workflow's output agrees in each; a queue entry passes only with the record, the trees and the head commit all agreeing, and otherwise needs the recorded exception; spec 133's cases under owner still hold; a revision 38 project upgrades."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
---

# 134: Setup profile revision 39: under delivery, only the completion shape is exempt

## 1. Purpose

Spec 133 section 3.3 says that with the policy `delivery` the gate names a
move to complete and requires nothing, and its section 4 leaves such a move
to the review. That was the scope the owner set for it. This repository
commits `delivery` (#522), so spec 133's rule never applied here, and #647
moved spec 096 to `complete` by hand with no owner exception.

Spec 085 lets one thing complete a spec without a person: the completion
commit `land open` builds (its sections 3.3 and 3.4). This revision keeps
that and nothing else. Under `delivery`, a move to complete needs the owner
unless the candidate has that commit's shape.

## 2. Territory

This spec establishes no file. It changes the `ci-gate.sh` and
`statecraft-ci.yml` templates under
`crates/statecraft-home/profiles/github-actions-rust/`, the revision and its
obligation line in `crates/statecraft-home/src/setup.rs`, and the tests
under `crates/statecraft-home/tests/`, all under the `extends` edge on
`crates/statecraft-home/`. No setup parameter is added, and no code of
`land open` changes.

## 3. Behavior

### 3.1 The rule under delivery

Spec 133 sections 3.1, 3.2 and 3.4 are unchanged: what a move to complete
is, how the policy is read at the base, and that setting the policy to
`delivery` under `owner` is the owner's act. Under `owner` nothing changes.

Where the policy at the base is `delivery` and the candidate moves at least
one spec to complete, the gate tests the completion shape of section 3.2.
A candidate that has it is named, with the policy, and nothing is required
of it: no exception, and no comment is read. Any other candidate is under
spec 133 section 3.3 as if the policy were `owner`: the owner exception on
a pull request, the recorded exception in the merge queue, and so spec
119's signature. The gate says the first thing that is not the shape. On a
push the move is reported.

### 3.2 The completion shape

The **fork point** is the merge base of the base and the head: the commit
the candidate's changes are read from. The gate reads, with `git` and
without spec-spine:

1. **One parent.** The head has exactly one parent. A merge is not the
   shape.
2. **Something under it.** The parent is not the fork point. A candidate
   whose only commit is the flip delivers nothing.
3. **The paths.** The head differs from its parent in exactly one
   `specs/<id>/spec.md`, with `<id>` one path segment, and otherwise only
   in paths under the derived directory. That directory is the
   `derived_dir` of the `[layout]` table of `spec-spine.toml` at the fork
   point, `.derived` when none is declared, read as the policy guard reads
   it (spec 077). A value that is empty, absolute, holds `..` or a
   character outside letters, digits, `.`, `_`, `-` and `/` is not read,
   and no candidate then has the shape.
4. **The one line.** That file differs from its parent's in exactly one
   line, added and removed once. The old line begins `implementation:`, the
   new line is exactly `implementation: complete`, the parent's front
   matter holds exactly one `implementation:` line, and the front matter
   reads `complete` at the head and not at the parent.
5. **The message.** The head's message, trailing line breaks aside, is
   exactly `statecraft: <id> implementation complete`.
6. **Pending at the fork point.** There the spec reads `status: approved`
   and `implementation` of `pending` or `in-progress` (spec 085 section
   3.3, the second condition).
7. **No lifecycle under it.** No `spec.md` changed between the fork point
   and the head's parent reads a different `status` or `implementation` at
   the two.

Items 3, 4 and 5 are spec 085 section 3.4's bound, edit and message. Item 7
is its section 3.1: a candidate never changes a lifecycle.

### 3.3 The line in the body

On a pull request the shape also requires the body to carry `land open`'s
line for a completed delivery (spec 085 section 3.5), naming the head:

```text
Statecraft-Completion: delivery <one word> commit <the head commit>
```

as a whole line, carriage returns aside. The body is read from the runner's
event record (`GITHUB_EVENT_PATH`), is written to a file and matched, and is
never printed. The managed workflow already runs on an edited pull request,
so a body corrected later is judged again. The word is the policy's digest;
the gate does not recompute it.

### 3.4 The merge queue

A queue entry is one squashed commit on the group's base. Its pull
request's commits are not in the group, so sections 3.2 and 3.3 cannot be
read from the two trees. The gate asks nothing for a move to complete under
`delivery` only when all three of these hold:

- **The record.** The run recorded for the entry's pull request at its head
  (spec 119 section 3.3 reads the same record) shows `ci-gate` ended
  `success` and the owner exception `skipped`. Under this revision a pull
  request that moves a spec to complete under `delivery` ends that way only
  with the shape.
- **The two trees.** Between the group's base and head, exactly one
  `spec.md` reads a different `status` or `implementation`, it is a
  `specs/<id>/spec.md`, and it goes from `approved` and `pending` or
  `in-progress` to `approved` and `complete`.
- **The head commit.** The pull request has at least two commits, and its
  head, read with one API request, has one parent, the message of section
  3.2 item 5 for that `<id>`, and a file list of fewer than 300 entries in
  which every path is that `spec.md` or under the derived directory the
  group's base declares, and that `spec.md` has one line added and one
  removed.

The third guards the change of revision: a pull request judged by revision
38, which passed any flip under `delivery`, shows the same record.

When any of them does not hold, or cannot be read, the entry is under spec
133 section 3.3: its recorded owner exception must be `success`, and spec
119 verifies the signature again. The gate says which did not hold.

### 3.5 What fails closed

Each of these leaves a move to complete under `delivery` needing the owner
exception, and the gate names it: a derived directory it does not read; no
event record, or one with no such line; a head that is a merge; a record,
a pull request or a commit the API does not return; a file list of 300 or
more. The policy and the derived directory are read at the base and the
fork point, never from the head.

### 3.6 What stays open

**The gate proves a shape. It does not prove who made the commit.** The
completion commit is deterministic: one fixed line, shards the pinned
producer regenerates, a fixed message. A person or an agent who appends
that commit by hand as the last commit of a work pull request, and writes
the body line, produces the same bytes `land open` would, and passes.

What that candidate skipped is spec 085 section 3.3: an acceptance in force
that ran the spec's whole suite, and a `land` decision on the record. Both
live in the run record on the operator's machine. Nothing of them reaches
the repository or the host, and `land open` signs its commits with the same
key a session signs with, so the gate has nothing to tell the two apart.

So this revision refuses a bare flip, a flip mixed into other work, and a
flip that carries anything beside the line and its shards. It does not
refuse an imitation of the whole shape.

The intended closure is a delivery record signed by a host key: `land open`
signs the repository, the pull request, the completion commit and the
policy's digest, and the gate verifies that signature against a key the
base pins, as it verifies the owner's. That needs spec 127 (the host
signing key), which is a draft, and is a later amending spec. A check that
re-runs the spec's suite in CI is the alternative the owner kept in
reserve.

### 3.7 The workflow, the plan and the upgrade

The governance job's `Authority change` step applies sections 3.2 and 3.3
with the same three functions and reports the result as its `completion`
output, so the `review-exception` job runs for a move that is not the shape
and does not run for one that is. `ci-gate` recomputes it and never reads
the output.

Every plan carries a `revision 39:` line among its obligations. A revision
38 project upgrades in one ordinary plan: `ci-gate.sh` and
`statecraft-ci.yml` are replaced, every other managed file keeps its bytes
apart from the revision and identity it names, and a recorded
`governance.owner_signers` is kept. The pull request that adopts revision
39 is judged by revision 38.

## 4. Out of scope

- Attribution of the completion commit to `land open` (section 3.6).
- Recomputing spec 085 section 3.3's acceptance in CI.
- Any change to `land open`, to its record or to the body it writes.
- An edit of an approved spec's text, which stays with the review.
- This repository's and other repositories' adoptions of revision 39.

## 5. Resolved decisions

**2026-12-08: the owner's decisions this spec encodes.** After #647, the
owner decided: "Narrow the rule under delivery: only the completion commit
that land open itself makes is exempt; any other flip needs the owner's
signature." Told that the gate can prove the shape of that commit and not
its maker, and offered the shape test, a signed delivery record and a
recomputed suite, the owner decided: "I agree with your position, lets do A
and C. If that does not work how we want it we can do B later too." This
spec is A. The spec arrives `approved` on those decisions.

**2026-12-08: the parent need not sit on the base.** Spec 085 puts the
completion commit on the delivered commit, whose parent is the run's base.
A redelivery (spec 087 section 3.5) adds a delivered commit on the delivered
head and decides completion with it, so `land open` itself produces a completion
commit over a chain. Item 2 therefore asks only that something lies under
the head.

**2026-12-08: item 7 compares two trees, not every commit.** A first
delivery that completed leaves a completion commit under a redelivered
one, whose tree is the accepted candidate's and holds the spec pending
again. Refusing any commit that touches a lifecycle would refuse that
chain. What the delivered work may not do is leave a lifecycle moved, and
that is the comparison of the fork point with the head's parent.

**2026-12-08: the body comes from the event record.** It is on the runner
with no request, it is the body the run was started for, and the workflow
needs no new expression. A body edited after the run started is judged by
the run the edit starts.

**2026-12-08: the queue rests on the record, and checks what it can.** The
commits could be fetched in the queue with the job's token, which would put
a credentialed fetch into the gate. The pull request's own `ci-gate` has
already judged those commits at the head the queue names, and revision 26
(spec 068) already admits a queue entry on that record. The two trees and
one API read of the head commit are added so that a record made by revision
38 does not carry a flip through.

**2026-12-08: spec 133's delivery test is replaced.** Its case that a bare
flip under `delivery` passes is now false, so the test is split: the cases
on setting the policy keep their assertions under a new name, and this
spec's verification replaces spec 133's (`amends_verification`).

## Verification

Each line is one command. The tests make their own throwaway keys with
`ssh-keygen` and need it on `PATH`.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows the_completion_commit_of_a_delivery_needs_no_owner_exception
cargo test -p statecraft-home --locked --test setup_workflows any_other_move_to_complete_under_delivery_needs_the_owner_exception
cargo test -p statecraft-home --locked --test setup_workflows a_queued_delivery_is_established_again_or_needs_the_recorded_exception
cargo test -p statecraft-home --locked --test setup_workflows a_move_to_complete_needs_the_owner_exception_under_the_owner_policy
cargo test -p statecraft-home --locked --test setup_workflows a_spec_arriving_complete_is_named_twice_and_signed_once
cargo test -p statecraft-home --locked --test setup_workflows setting_the_delivery_policy_is_the_owners_act_under_the_owner_policy
cargo test -p statecraft-home --locked --test setup_workflows an_approved_owner_exception_needs_the_owners_signature_over_the_head
cargo test -p statecraft-home --locked --test setup_workflows a_queue_entry_whose_exception_was_approved_is_verified_again
cargo test -p statecraft-home --locked --test setup_workflows inverting_a_blocking_branch_of_ci_gate_is_noticed
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_thirty_seven_project_upgrades_to_revision_thirty_eight
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_thirty_eight_project_upgrades_to_revision_thirty_nine
```
