---
id: "133-mechanical-completion-rule"
title: "Setup profile revision 38: under the completion policy owner, a move of a spec to complete needs the owner exception, read from the two trees and not from the review"
status: approved
implementation: complete
created: "2026-12-08"
summary: >
  Amends specs 002, 024, 085 and 119. Spec 119 attached the owner's signature
  to the rules that already require the owner exception, and left a move of a
  spec's implementation to complete to the AI review: the gate saw one only
  when the review raised a finding. A pull request then moved a spec to
  complete with no finding raised, and nothing asked the owner. The owner
  decided on 2026-12-08 to make the rule mechanical, scoped to the
  completion policy owner. Revision 38 has ci-gate read, from the base and
  the candidate, each changed spec.md whose implementation becomes complete,
  and read the completion policy of spec 085 at the base. Where that policy
  is owner, or absent, the move needs the owner exception and so the owner's
  signature, exactly as a ratification does. Where it is delivery, the gate
  reports the move and asks nothing for it.
amends:
  - "002-environment-lifecycle"
  - "024-review-budget-and-ratification"
  - "085-delivery-completes-the-spec"
  - "119-signed-owner-exception"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "001-boundaries-and-authority"
  - "002-environment-lifecycle"
  - "024-review-budget-and-ratification"
  - "085-delivery-completes-the-spec"
  - "119-signed-owner-exception"
obligations:
  - id: "R-1"
    kind: requirement
    text: "ci-gate reads a move to complete from the two trees and from no job's claim: a spec.md among the candidate's changed paths whose frontmatter implementation is complete at the head and anything else, or absent, at the base; a spec.md absent at the base that is complete at the head is such a move."
    anchor: "3-1-what-a-move-to-complete-is"
  - id: "R-2"
    kind: requirement
    text: "The completion policy is the member project.review.completion of .statecraft/environment.json, read at the base commit and never from the candidate; the word delivery is delivery, and an absent declaration, an absent member, any other value and a declaration that does not parse are owner."
    anchor: "3-2-the-completion-policy-at-the-base"
  - id: "R-3"
    kind: requirement
    text: "Where the policy at the base is owner, a move to complete requires the owner exception on a pull request and the exception recorded for the entry's pull request in the merge queue, whatever the review reported, and so the owner's signature of spec 119; on a push it is reported; where the policy at the base is delivery the gate names the move, says the policy, and requires nothing for it."
    anchor: "3-3-where-the-gate-requires-the-owner"
  - id: "R-4"
    kind: requirement
    text: "A pull request that is a ratification and a move to complete at once, as a spec arriving approved and complete is, is named as both, and one approved exception with one signature admits both."
    anchor: "3-3-where-the-gate-requires-the-owner"
  - id: "R-5"
    kind: requirement
    text: "Where the policy at the base is owner, a candidate that changes the declaration so that the head's policy is delivery requires the owner exception by the same rule, and is named with the moves to complete."
    anchor: "3-4-setting-the-policy"
  - id: "R-6"
    kind: requirement
    text: "The governance job of the managed workflow reports the same reading as its completion output, and the review-exception job runs when that output is true; the output only decides whether the exception job runs, and ci-gate recomputes the reading and never reads it."
    anchor: "3-5-the-workflow"
  - id: "I-1"
    kind: invariant
    text: "Nothing the candidate carries narrows the rule: the policy is the base's, a base the gate cannot read as delivery keeps the rule, the review's verdict is not consulted, and every rule of the gate that required the owner exception before this revision is unchanged."
    anchor: "3-2-the-completion-policy-at-the-base"
  - id: "R-7"
    kind: requirement
    text: "Every plan carries a revision 38 line among its obligations; a revision 37 project upgrades in one ordinary plan in which ci-gate.sh and the CI workflow are the only templates that change beyond the revision and identity they name; a recorded governance.owner_signers is kept; no required remote check and no branch-protection authority changes."
    anchor: "3-6-the-plan-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "With the review reporting nothing, the rendered gate blocks a spec moved from pending, from in-progress and from no implementation line to complete under an absent, an owner, an unknown and an unreadable policy, passes it with the exception approved and signed, blocks it unsigned, and judges the queue entry the same way; a push reports it; under delivery at the base it passes with no exception and says why; a spec arriving approved and complete is named twice and signed once; setting the policy to delivery under owner is blocked, with and without a move; a complete spec edited, a move short of complete, a deleted spec and the word outside the front matter are not moves; the workflow's output agrees in each case; inverting either new blocking branch is noticed; a revision 37 project upgrades."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
---

# 133: Setup profile revision 38: a move to complete needs the owner, mechanically

## 1. Purpose

Marking a spec complete is the owner's act (spec 085 section 3.7). Spec 119
made the owner's act a signature the gate verifies, and attached it to the
rules that already require the owner exception. A move to `implementation:
complete` was not among them: it reached the exception only when the AI
review reported it as an `authority` finding (spec 119 section 4, first
bullet, and its section 5 entry of 2026-12-08). Pull request #638 moved
spec 100 to `complete`, the review raised no finding, and the gate asked the
owner for nothing.

This revision adds the rule spec 119 named as a later amendment. The gate
reads the move from the two trees, as it reads a ratification, and requires
the owner exception for it where a person completes a spec. Where the owner
has committed spec 085's `delivery` policy, the rule does not apply, so the
completion `land open` makes under that policy is not refused.

## 2. Territory

This spec establishes no file. It changes the `ci-gate.sh` and
`statecraft-ci.yml` templates under
`crates/statecraft-home/profiles/github-actions-rust/`, the revision and its
obligation line in `crates/statecraft-home/src/setup.rs`, and the tests
under `crates/statecraft-home/tests/`, all under the `extends` edge on
`crates/statecraft-home/`. No setup parameter is added.

## 3. Behavior

### 3.1 What a move to complete is

Among the paths the candidate changes from its fork point
(`BASE...HEAD`, the list the ratification rule reads), each `spec.md` is
read at the head and at the base. Its `implementation` is the first
`implementation:` line of its front matter, with quotes and trailing blanks
removed, read as `status` is read for a ratification and without
spec-spine. The spec **moves to complete** when that value is `complete` at
the head and anything else at the base: `pending`, `in-progress`, no such
line, or no such file. A spec that arrives new and `complete` therefore
moves to complete, and a renamed `spec.md` reads as one that arrives.

A complete spec whose text is edited, a spec that moves to any value other
than `complete`, a deleted spec, and the word outside the front matter are
not moves. The gate names each move as `<path> (<base value or absent> ->
complete)`.

### 3.2 The completion policy at the base

Who completes a spec is spec 085 section 3.2's completion policy: the member
`project.review.completion` of `.statecraft/environment.json`. The gate
reads it with `jq` from the base commit, as it reads its own policy, and
never from the candidate.

| The base holds | The gate reads |
|---|---|
| The string `delivery` | `delivery` |
| The string `owner`, no member, no `review`, no `project`, no declaration | `owner` |
| Any other value, or a declaration that does not parse | `owner` |

`land open` refuses a value it does not know (spec 085 section 3.2). The
gate does not refuse: it keeps the rule. A base it cannot read as `delivery`
is one where a person completes a spec, so nothing a base or a candidate
can malform turns the rule off. The review's verdict is not consulted in
either direction: a move the review did not report is still a move, and a
finding the review raises still needs what it needed before.

### 3.3 Where the gate requires the owner

With the policy `owner` and at least one move to complete, or the policy
change of section 3.4:

- **On a pull request**, the owner exception job must have ended `success`
  for this run. Otherwise the gate blocks, naming the job and how it ended.
  With the exception approved, spec 119's flag is set by the same line that
  sets it for a ratification, so the gate then requires the owner's
  signature over this pull request and head.
- **In the merge queue**, the exception recorded for the entry's pull
  request at its head must be `success`, read as the ratification rule reads
  it; spec 119 section 3.3 then verifies the signature again.
- **On a push** the move is reported: it was approved on its pull request.

A pull request that is also a ratification, as a spec arriving `approved`
and `complete` is, sets the same flag once. The gate names the ratification
and the move to complete separately, and one approved exception with one
signature admits both.

With the policy `delivery`, the gate names each move, says the policy at the
base is `delivery`, and requires nothing: no exception, and no signature is
read. A ratification under `delivery` still needs the owner, because no
committed value moves a spec to `approved` (spec 085 section 3.7).

The adoption is judged as a ratification in an adoption is: the rule
applies, and spec 119's signature is not asked of a base that carries no
policy.

### 3.4 Setting the policy

Under the policy `owner`, a candidate whose changed paths include the
declaration and whose head reads `delivery` requires the owner exception by
the rule of section 3.3. The gate names it beside any move, as
`.statecraft/environment.json (project.review.completion: owner ->
delivery)`. A change to another member of the declaration, and a change
from `delivery` to `owner`, require nothing.

### 3.5 The workflow

The `review-exception` job runs only when the workflow's own conditions say
so, and the gate blocks a required exception that was skipped. The
governance job's `Authority change` step therefore computes the reading of
sections 3.1, 3.2 and 3.4 as it computes `ratification`, and reports it as a
`completion` output; the `review-exception` job's condition admits
`completion == 'true'`, and its one step echoes the value. As with the two
outputs beside it, `ci-gate` never reads this one.

### 3.6 The plan and the upgrade

Every plan carries a `revision 38:` line among its obligations. A revision
37 project upgrades in one ordinary plan: `ci-gate.sh` and
`statecraft-ci.yml` are replaced, every other managed file keeps its bytes
apart from the revision and identity it names, and a recorded
`governance.owner_signers` is kept.

Each run reads `ci-gate.sh` at the base, so the pull request that adopts
revision 38 is judged by revision 37, and every later one by revision 38.

## 4. Out of scope

- A move to complete where the base's policy is `delivery`. The gate cannot
  tell `land open`'s completion commit from a hand-written one without
  recomputing spec 085 section 3.3, so there a move in any shape reaches
  the owner as it did before this revision: through the review's finding.
- An edit of an approved spec's text. Spec 119 section 4 left it to the
  review, and it stays there.
- What `land open` writes, and when (spec 085 sections 3.3 and 3.4). Both
  are unchanged, and so is every verb of the product.
- Adding the declaration to the gate's authority set. Only the one member
  is read, and only its move to `delivery` (section 3.4).
- This repository's and other repositories' adoptions of revision 38.

## 5. Resolved decisions

**2026-12-08: the owner's decision this spec encodes.** Spec 119 left a
mechanical rule for flips to the owner, because one would refuse spec 085's
`delivery` completion. After #638 moved spec 100 to `complete` with no
finding raised, the owner decided on 2026-12-08 to build the mechanical
rule, scoped to the completion policy `owner`. The spec arrives `approved`
on that decision.

**2026-12-08: under `delivery` the rule is off, not narrowed.** The scope
the owner set is the policy, not the shape of the pull request. A rule that
admitted only `land open`'s commit under `delivery` would have the gate
recompute spec 085's conditions from a pull request it cannot attribute,
which spec 085 section 4 lists as its own later check.

**2026-12-08: the rendered gate is the member's second reader.** Spec 085's
entry of 2026-12-04 says only `land open` reads the value, and its section
3.7 that nothing in CI gates a move to `complete`. Both described the
product before this revision, and this spec amends them: the gate rendered
into a project now reads the member too, at the base, with `jq`, and no
verb of the product reads it that did not.

**2026-12-08: anything the gate cannot read as `delivery` is `owner`.** The
product's reader refuses an unknown value, and `land open` can afford to: a
refusal there delivers nothing. A gate that refused would block every pull
request of a repository whose declaration is malformed, and one that read
the unknown as `delivery` would let a malformed base turn the rule off. The
rule is kept instead.

**2026-12-08: setting the policy to `delivery` is under the rule.** The
declaration is not in the gate's authority set, so without section 3.4 one
pull request the review let through could set `delivery` and every later
flip would need no one. Spec 085 section 3.7 already says the owner commits
that value in a change of their own; the gate now holds the change to it.
The whole declaration was not added to the authority set, because every
re-render and pin move rewrites it and each would then need the owner.

**2026-12-08: one flag, one signature.** The rule is written beside the
ratification rule and feeds spec 119's single flag, so a spec that arrives
`approved` and `complete` asks the owner once. The two are still named
separately in the output, because they are two acts.

**2026-12-08: the workflow gains an output instead of reusing
`ratification`.** The exception job has to run for the owner to approve
it, so a gate-only revision would block every flip with no way through.
Reporting a move to complete as `ratification=true` would have kept the
workflow's bytes and made the job's log say something false.

## Verification

Each line is one command. The tests make their own throwaway keys with
`ssh-keygen` and need it on `PATH`.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows a_move_to_complete_needs_the_owner_exception_under_the_owner_policy
cargo test -p statecraft-home --locked --test setup_workflows a_spec_arriving_complete_is_named_twice_and_signed_once
cargo test -p statecraft-home --locked --test setup_workflows the_delivery_policy_at_the_base_leaves_a_move_to_complete_alone
cargo test -p statecraft-home --locked --test setup_workflows an_approved_owner_exception_needs_the_owners_signature_over_the_head
cargo test -p statecraft-home --locked --test setup_workflows a_queue_entry_whose_exception_was_approved_is_verified_again
cargo test -p statecraft-home --locked --test setup_workflows inverting_a_blocking_branch_of_ci_gate_is_noticed
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_thirty_seven_project_upgrades_to_revision_thirty_eight
```
