---
id: "166-review-completion-value"
title: "Setup profile revision 47: under the completion policy review, a move of a spec to complete is admitted by a no-findings AI review of its head, and needs the owner exception otherwise"
status: approved
implementation: complete
created: "2026-12-18"
summary: >
  Amends specs 002, 012, 085, 133 and 134. Under revision 46 every hand-made
  move of a spec to complete needs the owner's signed exception. Revision 47
  adds a third declared completion policy, review: a move to complete needs
  no owner exception when the AI review of the run returned no-findings, and
  needs it as today otherwise. Authority changes and ratifications are
  unchanged; the value is read at the base and absent still means owner;
  doctor --remote names it; a later value, platform, is reserved.
amends:
  - "002-environment-lifecycle"
  - "012-remote-desired-state"
  - "085-delivery-completes-the-spec"
  - "133-mechanical-completion-rule"
  - "134-delivery-completion-narrowed"
extends:
  # The profile templates, the revision and its line, doctor's field, review
  # status's count, and their tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The completion reader admits review and reserves platform.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # land open's tests under review and platform.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "001-boundaries-and-authority"
  - "002-environment-lifecycle"
  - "012-remote-desired-state"
  - "024-review-budget-and-ratification"
  - "068-finding-severity"
  - "085-delivery-completes-the-spec"
  - "119-signed-owner-exception"
  - "133-mechanical-completion-rule"
  - "134-delivery-completion-narrowed"
  - "141-owner-signers-required"
  - "159-runner-listener-environment-failure"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The completion policy read at the base by ci-gate and by the governance job is review exactly when project.review.completion is the string review; delivery stays delivery, and an absent declaration, an absent member, the reserved word platform, any other value and a declaration that does not parse stay owner; nothing is read from the candidate."
    anchor: "3-1-the-value-and-how-it-is-read"
  - id: "R-2"
    kind: requirement
    text: "On a pull request under review, a move to complete requires nothing more when the ai-review job of this run ended success with result no-findings; with any other result, findings answered or not, a skipped class, or no result, it requires the owner exception and so the owner's signature exactly as spec 133 section 3.3 requires it under owner."
    anchor: "3-2-the-rule-under-review"
  - id: "R-3"
    kind: requirement
    text: "In the merge queue under review, a move to complete read from the group's two trees requires nothing more when the review recorded for the entry's pull request at its head is no-findings and that run's ci-gate ended success; otherwise the recorded owner exception must be success, and spec 119 verifies the signature again; on a push the move is reported."
    anchor: "3-3-the-merge-queue-and-the-push"
  - id: "I-1"
    kind: invariant
    text: "Under review an authority change, a ratification, a review with findings, a skipped release-candidate review and a change of the policy each require the owner exception and the signature exactly as under revision 46; the value loosens only the rule of spec 133 for a move to complete."
    anchor: "3-4-what-does-not-loosen"
  - id: "R-4"
    kind: requirement
    text: "A candidate whose head declaration reads a policy other than owner and other than the base's requires the owner exception whatever the base's policy, and is named with the moves to complete; a change to owner requires nothing."
    anchor: "3-5-setting-the-policy"
  - id: "R-5"
    kind: requirement
    text: "The product's reader of project.review.completion reads review as a policy under which land open does not complete, recorded as not-configured; it refuses platform, naming it as reserved for a later spec, and refuses every other unknown value as today."
    anchor: "3-6-the-reader-in-the-product"
  - id: "R-6"
    kind: requirement
    text: "doctor --remote reports review.completion: drifted, a finding, when the declaration on the default branch declares review, with a reason saying a model's verdict admits a move to complete with no person; matching for owner, delivery or none; unavailable or unauthorized when the file cannot be read."
    anchor: "3-7-doctor-names-the-value"
  - id: "R-7"
    kind: requirement
    text: "The governance job's completion output is true where the owner exception is needed for a move to complete or a policy change under the rules above, and review where the policy at the base is review and a spec moves to complete; the review-exception job runs for review only when ai-review's result is not no-findings; ci-gate recomputes the reading and never reads the output."
    anchor: "3-8-the-workflow-the-plan-and-the-upgrade"
  - id: "R-8"
    kind: requirement
    text: "Every plan carries a revision 47 line among its obligations; a revision 46 project upgrades in one ordinary plan in which ci-gate.sh and the CI workflow are the only templates that change beyond the revision and identity they name; a recorded governance.owner_signers is kept; no required remote check and no branch-protection authority changes."
    anchor: "3-8-the-workflow-the-plan-and-the-upgrade"
  - id: "R-9"
    kind: requirement
    text: "A plan that writes review into project.review.completion, from init or env upgrade, prints section 3.9's list verbatim before it applies and its record carries that the list was shown; doctor's review.completion finding repeats the list."
    anchor: "3-10-the-list-is-shown"
  - id: "R-10"
    kind: requirement
    text: "review status reports, for the head it reads, the number of AI review verdicts recorded on that head and each earlier verdict in order; the gate still reads only this run's verdict and never the count."
    anchor: "3-11-re-runs-are-counted"
  - id: "V-1"
    kind: verification
    text: "Under review at the base the rendered gate passes a move to complete with no-findings and no exception, bare and inside other work; blocks it with findings, answered findings, each skipped class and no result, and passes those once the exception is approved and signed; still blocks an authority change and a ratification beside a no-findings move; a queue entry passes only on a recorded no-findings with its ci-gate success; owner to review, delivery to review and review to delivery are blocked without the exception, review to owner is not; review in the candidate only reads owner; platform reads owner; spec 133's and 134's cases hold; the workflow's output agrees in each; land open records not-configured under review and refuses platform; doctor --remote reports review drifted; a revision 46 project upgrades."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/src/remote_state.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
      - "crates/statecraft-environment/src/completion.rs"
      - "crates/statecraft-cli/src/completion.rs"
---

# 166: Setup profile revision 47: the completion policy review

## 1. Purpose

Under spec 133 (revision 38) a move of a spec to `implementation: complete`
needs the owner exception where the completion policy is `owner` or absent,
and under spec 134 (revision 39) where it is `delivery` unless the candidate
is shaped like `land open`'s completion commit. Specs 119 and 141 make the
exception the owner's signature over the exact head.

A downstream repository on a private GitHub Team plan cannot put a required
reviewer on its exception Environment, so the signature is its only owner
act, and it flips specs by hand inside the implementing pull request: under
either value every such flip needs the owner's signature. This revision adds
a third value, `review`, under which the AI review verdict decides a move to
complete, and nothing else.

## 2. Territory

This spec establishes no file. The implementing change edits the `ci-gate.sh`
and `statecraft-ci.yml` templates under
`crates/statecraft-home/profiles/github-actions-rust/`, the revision and its
obligation line in `crates/statecraft-home/src/setup.rs`, the doctor field in
`crates/statecraft-home/src/remote_state.rs`, the policy reader in
`crates/statecraft-environment/src/completion.rs`, `land open`'s use of it in
`crates/statecraft-cli/src/completion.rs`, and their tests. It declares its
additive `extends` edges when it is built; a draft declares none. No setup
parameter is added.

## 3. Behavior

### 3.1 The value and how it is read

`project.review.completion` (spec 085 section 3.2) gains one value:

| The base holds | The gate reads |
|---|---|
| The string `delivery` | `delivery` |
| The string `review` | `review` |
| `owner`, no member, no declaration, `platform` (section 3.6), any other value, a declaration that does not parse | `owner` |

It is read at the base, as spec 133 section 3.2 reads it, never from the
candidate, so a repository that does not write the word is not loosened. A
gate of revision 46 or earlier reads `review` as `owner`.

### 3.2 The rule under review

Spec 133 section 3.1 is unchanged: what a move to complete is, and how each
is named. Where the policy at the base is `review` and the candidate moves
at least one spec to complete, on a pull request:

- When the `ai-review` job of this run ended `success` with `result`
  `no-findings`, the gate names each move, says the policy and the verdict,
  and requires nothing for it: no exception, and no comment is read.
- Otherwise the move is under spec 133 section 3.3 as if the policy were
  `owner`: the owner exception job must have ended `success`, and spec 119's
  signature over this pull request and head is then required. This covers
  `findings`, `findings` every one answered by a review note (spec 068),
  every `skipped:<class>`, and a missing or unknown result.

The verdict is the one spec 068's rule reads: the `ai-review` job's
`result` output in this run's needs record. A new push makes a new verdict.

### 3.3 The merge queue and the push

In the merge queue the moves are read from the group's two trees as spec
133 reads them. The gate asks nothing for them only when the review recorded
for the entry's pull request at its head (the record spec 119 section 3.3
and revision 3 read, whose subject names that pull request and head) is
`no-findings` and that run's `ci-gate` ended `success`. Otherwise the
recorded owner exception must be `success`, and spec 119 verifies the
signature again. The gate says which held. On a push the move is reported:
it was judged on its pull request.

### 3.4 What does not loosen

Every rule that required the owner exception under revision 46 still
requires it, with the signature: an authority change (revision 5), a
ratification (spec 024 section 3.5), findings not all answered (spec 068), a
release candidate whose review was skipped, and a policy change (section
3.5). A no-findings verdict admits a move to complete and nothing else; one
signature admits everything else a pull request needs (spec 133 section
3.3). A candidate that edits the review workflow changes the authority set.

### 3.5 Setting the policy

Spec 133 section 3.4 is generalised. A candidate whose changed paths include
the declaration, and whose head reads a policy that is neither `owner` nor
the base's, requires the owner exception whatever the base's policy is. It
is named beside any move as `.statecraft/environment.json
(project.review.completion: <base> -> <head>)`. So `owner -> review`,
`delivery -> review`, `review -> delivery` and `owner -> delivery` each need
the owner, and a change to `owner` needs no one.

### 3.6 The reader in the product

Spec 085 section 3.2's reader admits `review`. `land open` reads it as it
reads `owner`: delivery does not complete the spec, the body says
`Statecraft-Completion: owner not-configured`, and a person completes it in
a pull request the gate judges under section 3.2.

The word `platform` is reserved for a policy that defers to the platform's
authority policy (the platform's draft spec 021). It is not built: the
reader refuses it, exit 2, naming the member and saying it is reserved for
a later spec, and the gate reads it as `owner`. When the platform can take
the act, declaring or changing the completion value is to be an owner act
confirmed from the phone, with section 3.9's list on the card; the later
spec that defines `platform` states it.

### 3.7 doctor names the value

`doctor --remote` gains one field, `review.completion`, read from
`.statecraft/environment.json` on the default branch through the host, as
spec 141's `reviewException.ownerAct` reads the policy there. It is
`drifted` when the file declares `review`, with the reason "a move to
complete is admitted by the AI review's verdict with no person asked"
followed by section 3.9's list (section 3.10);
`matching` for `owner`, `delivery`, no member or no file; and `unavailable`
or `unauthorized` when the read fails, as the existing fields report it.
Under spec 012 section 3.2 a `drifted` field is a finding, which a
repository that declares `review` keeps for as long as it does.

### 3.8 The workflow, the plan and the upgrade

The governance job's `completion` output is `true` where the exception is
needed whatever the review says (a policy change, a move under `owner`, a
move under `delivery` that is not the shape), `review` for a move under
`review`, and `false` otherwise; the `review-exception` job also runs for
`completion == 'review'` with an `ai-review` result other than
`no-findings`. `ci-gate` recomputes everything and never reads the output.
Every plan carries a `revision 47:` line; a revision 46 project upgrades in
one ordinary plan replacing `ci-gate.sh` and `statecraft-ci.yml`, keeping a
recorded `governance.owner_signers`, and is judged by revision 46.

### 3.9 What an adopter gives up

- **A person.** Under `owner` the owner signs every completion; under
  `review` a model reviewer's verdict admits it. An AI review that returns
  `no-findings` on a flip that is wrong (code not actually complete, a
  requirement unbuilt, a test that does not test it) lands with no human.
- **The suite.** `delivery` exempts only a completion `land open` decided
  after an acceptance in force ran the spec's whole suite (spec 085 section
  3.3), though the gate proves only the commit's shape (spec 134 section
  3.6). `review` asks for no acceptance: the reviewer reads the diff's
  hunks, not the spec's verification run.
- **A deterministic answer.** One head can draw `findings`, then
  `no-findings` on a re-run; the gate counts no earlier verdict, so
  re-running the review until it passes admits the move.
- **A signed record.** The owner's signature records who completed the
  spec; under `review` the record is the review's evidence artifact, kept
  for the run's retention period.
- **What it keeps.** A review with findings, a skipped review and every
  other reserved act still need the owner. Compared with `delivery`,
  `review` admits a hand-made flip anywhere in a pull request and needs no
  run of the product; `delivery` admits only the completion commit and does
  not depend on the reviewer's verdict for the flip.

### 3.10 The list is shown

The value is never declared silently. A plan that writes `review` into
`project.review.completion`, from `init` or from `env upgrade`, prints
section 3.9's list verbatim before it applies, and its record carries that
the list was shown. A hand edit writes no plan, so `doctor --remote` reports
it (section 3.7), and its finding repeats the same list.

### 3.11 Re-runs are counted

No person decides under `review`, so re-running the review until it is
clean must be visible. Every AI review verdict on a head is kept as its own
check run (spec 062), and `review status` reports for the head it reads how
many verdicts were recorded on it and each earlier verdict in order. A head
admitted after three runs shows the two earlier `findings`. The gate still
reads only this run's verdict (section 3.2) and never the count.

## 4. Out of scope

- The `platform` value's meaning, and any reading of the platform's
  authority policy (section 3.6).
- A quorum of reviews, or a gate that refuses on the re-run count.
- Any change to the AI review itself, its prompt, or what it reports.
- An edit of an approved spec's text, which stays with the review.
- This repository's and other repositories' adoptions of revision 47.

## 5. Resolved decisions

**2026-12-18: the request this spec encodes, as direction.** A request was
relayed for the owner on 2026-12-18 from the owner's supervisor session: a
downstream repository on a private GitHub Team plan cannot put a required
reviewer on its review-exception Environment, so it needs the signed
exception, and under specs 133 and 134 every implementation-complete flip
it makes inside an implementing pull request would need the owner's
signature. It asked for a third declared value, `review`, with the shape
sections 3.1 to 3.7 give it. It named revision 46, which spec 159 took on
2026-12-14, so this is 47. The request is direction for this draft;
ratifying it is the owner's act.

**2026-12-18: the policy change rule is generalised.** Spec 133 section 3.4
named only `owner -> delivery`; with three values any move to a value other
than `owner` can loosen a rule, so section 3.5 holds each to the owner.

**2026-12-18: `platform` reads as `owner` in the gate and refuses in the
product.** This follows spec 133's entry that anything the gate cannot read
as a loosening keeps the rule, and spec 085's that `land open` refuses a
value it does not know.

**2026-12-18 (owner's decision): the seven recommendations.** Former
section 6 items 1 to 7. The owner took each recommendation:

1. The value is named `review`.
2. A move to complete is admitted inside the implementing pull request, not
   only in a bare flip.
3. Only the `ai-review` result of the same CI run on that head counts, and
   the recorded evidence for the pull request and head in the queue;
   answered findings still count as findings.
4. `doctor --remote` reports a repository that declares `review` as
   `drifted`, a finding.
5. `platform` is reserved, refused by the product and read as `owner` by
   the gate until the platform's policy exists and a later spec defines it.
6. This repository does not declare `review`; it stays at `delivery`.
7. `make verify SPEC=<n>` on the head is not required for now.

**2026-12-18 (implementation): where the list is shown today, and how the
re-run count is tested.** No `init` or `env upgrade` plan writes
`project.review.completion` today: the value is set by an edit of
`.statecraft/environment.json`. So R-9's plan half has no plan to attach to
yet, and the list reaches an adopter through `doctor --remote`'s finding
(section 3.7), which every declaration of `review` raises; a later change
that lets a plan write the value prints the list as R-9 says. R-10 is built
in `crates/statecraft-home/src/review_status.rs` and tested there by
`review_status::tests` cases, which the Verification block does not list.

**2026-12-19 (implementation): where review status puts the count.** The
answer carries `verdictsOnHead`, `{count, earlier}`: `count` includes the
verdict the gate reads, and `earlier` lists the others oldest first, each by
its check run and its result. Only a verdict whose record names this pull
request and head counts. The member is null where `review status` answers
before reading any check run (`stale`, `skipped:fork`).

**2026-12-19 (implementation): doctor on a value it cannot judge.**
Section 3.7 names the states for `review`, the other known values and a
failed read. A declaration whose value is none of `owner`, `delivery` or
`review` (the reserved `platform` included), or that does not parse, is
reported `unverified`: doctor cannot say which rule the gate applies there,
and `unverified` is a finding, so the repository is not reported clean.

**2026-12-19 (implementation): a policy change is never cleared by a
shortcut.** In the rendered gate a candidate that changes the completion
policy at the head always needs the owner exception: neither the delivery
shape nor a no-findings verdict clears it, whichever commit made the change.
Under revision 46 a pull request that changed the policy in an earlier
commit and ended in the completion commit's shape could pass under
`delivery`; revision 47 closes that. The block text names the change as
"changes the completion policy" in place of "sets the completion policy to
delivery".

**2026-12-19 (implementation): the list the gate prints is the spec's.**
When a pull request sets the completion policy to `review`, the rendered
gate prints section 3.9's list under "what an adopter gives up (spec 166
section 3.9):" in its output and its step summary, so the owner signs with
it in view. The test reads section 3.9 from this file and asserts the gate
prints it verbatim, so the two cannot drift apart.
**2026-12-19 (implementation): how land open words `review`.** Under
`review` land open completes nothing, as under `owner`: the body says
`Statecraft-Completion: owner not-configured`, and the record's detail names
the policy read at the base, `review`, so a reader sees which policy held.

## 6. Open for the owner

1. **The value's name.** Closed by the owner on 2026-12-18 (section 5):
   `review`. Kept as a numbered item so references to it hold.
2. **Bare flip or a flip inside an implementing pull request.** Closed by
   the owner on 2026-12-18 (section 5): a flip inside the implementing pull
   request is admitted. Kept as a numbered item so references to it hold.
3. **Which verdict, bound how.** Closed by the owner on 2026-12-18 (section
   5): this run's result, answered findings counting as findings. Kept as a
   numbered item so references to it hold.
4. **doctor's state.** Closed by the owner on 2026-12-18 (section 5):
   `drifted`, a finding. Kept as a numbered item so references to it hold.
5. **The reserved value's name.** Closed by the owner on 2026-12-18
   (section 5): `platform`. Kept as a numbered item so references to it hold.
6. **Whether this repository declares `review`.** Closed by the owner on
   2026-12-18 (section 5): no. Kept as a numbered item so references to it
   hold.
7. **Requiring the spec's own verification on the head.** Closed by the
   owner on 2026-12-18 (section 5): not now. Kept as a numbered item so
   references to it hold.

## Verification

Each line is one command; the tests are written by the implementing change.
The tests make their own throwaway keys with `ssh-keygen` and need it on
`PATH`.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows a_no_findings_review_admits_a_move_to_complete_under_the_review_policy
cargo test -p statecraft-home --locked --test setup_workflows any_other_verdict_under_the_review_policy_needs_the_owner_exception
cargo test -p statecraft-home --locked --test setup_workflows a_queued_move_under_the_review_policy_needs_a_recorded_no_findings_or_the_exception
cargo test -p statecraft-home --locked --test setup_workflows changing_the_completion_policy_away_from_owner_is_the_owners_act
cargo test -p statecraft-home --locked --test setup_workflows a_move_to_complete_needs_the_owner_exception_under_the_owner_policy
cargo test -p statecraft-home --locked --test setup_workflows any_other_move_to_complete_under_delivery_needs_the_owner_exception
cargo test -p statecraft-home --locked --test setup_workflows inverting_a_blocking_branch_of_ci_gate_is_noticed
cargo test -p statecraft-home --locked --test remote_desired_state the_review_completion_policy_is_named_
cargo test -p statecraft-environment --locked completion::
cargo test -p statecraft-cli --locked --test land the_review_completion_policy_
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_six_project_upgrades_to_revision_forty_seven
cargo test -p statecraft-home --locked --lib review_status::tests::
cargo test -p statecraft-cli --locked --test review_status
```
