---
id: "215-review-knows-required-acts"
title: "The review is told which owner acts the gate requires, and does not report that such an act is missing"
status: approved
implementation: in-progress
created: "2026-12-31"
summary: >
  Amends specs 041 and 056. The gate works out from the two trees when a change
  needs the owner's signed act, and blocks until it has it. The AI review does
  not know that and reports the same missing act as a finding, so a pull request
  that only waits for the owner shows a failed review. A new profile revision has
  the review job ask the base's own copy of the gate which acts it requires, and
  tell the reviewer. A missing act on that list is no finding. Everything else is
  reported as before, and the gate asks for the same acts as before.
amends:
  - "041-review-authority-context"
  - "056-review-guide"
extends:
  # The gate and review scripts, the managed guide, the revision and their tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "041-review-authority-context"
  - "056-review-guide"
  - "119-signed-owner-exception"
  - "133-mechanical-completion-rule"
  - "206-approved-text-needs-the-owner"
obligations:
  - id: "R-1"
    kind: requirement
    text: "ci-gate.sh owner-acts <base> <head> prints one line, a kind word of section 3.1 and a path, for each change from the base to the head for which the gate requires the owner exception whatever the review reports, decided by the same functions the gate decides with; it reads Git alone and takes no rule from the head."
    anchor: "3-1-the-list"
  - id: "R-2"
    kind: requirement
    text: "The review job runs that command from the copy of ci-gate.sh at the base and never from the candidate's; where the base has no such copy, no policy or no such command, or the command fails, the list is empty, and the review's comment and evidence record say so."
    anchor: "3-2-who-asks"
  - id: "R-3"
    kind: requirement
    text: "A path with a character outside letters, digits, dot, underscore, hyphen and slash, and every line after the hundredth, is left off the list, and the comment and the evidence record say how many were."
    anchor: "3-2-who-asks"
  - id: "R-4"
    kind: requirement
    text: "Where the list is not empty, the reviewer is given it as a trusted section and is told that the absence of an act on it is not a finding, and that every other defect is, the change's own claim to have that act included; where it is empty, the reviewer is asked exactly what it was asked before."
    anchor: "3-3-what-the-reviewer-is-told"
  - id: "R-5"
    kind: requirement
    text: "The list counts as fixed input under spec 041 section 3.2, and the evidence record holds it."
    anchor: "3-3-what-the-reviewer-is-told"
  - id: "I-1"
    kind: invariant
    text: "The gate requires the owner exception in every case in which it did before this revision and never reads the list; a verdict of findings needs what it needed before."
    anchor: "3-4-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.5's table gives the result that row names, with a stubbed reviewer and no provider."
    anchor: "3-5-scenarios"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ai-review.sh"
---

# 215: The review knows which owner acts the gate requires

## 1. Purpose

Some changes need the owner's signed act: a spec that becomes approved (spec
024), a move to complete (spec 133), a change to an approved spec's text (spec
206), and a change to the gate's own files. The gate works this out from the two
trees, asks no one, and blocks until the signature is there.

The reviewer is told none of this. It sees a spec move to `approved`, sees no act
by the owner, and reports that. The finding is true and adds nothing: the gate
asks for the same act, and the pull request waits for it either way. But the
review now shows a failure. A person cannot tell it from a failure that matters,
and learns to sign past a red review.

## 2. Territory

This spec establishes no file. The implementing change edits `ci-gate.sh`,
`ai-review.sh`, the managed review guide and the revision in
`crates/statecraft-home/`, and their tests, and declares its `extends` edge
there. This text declares none.

## 3. Behavior

### 3.1 The list

`ci-gate.sh` gains a command, `owner-acts <base> <head>`, beside the
`approved-text` of spec 206. It prints one line for each change that needs the
owner whatever the review says:

| Kind | The path | The gate's rule |
|---|---|---|
| `authority` | a file of the authority set | spec 002, profile revision 5 |
| `ratification` | a `spec.md` that becomes approved, or whose front matter is not in the plain form | spec 024 |
| `approved-text` | a `spec.md` approved at the base whose text changes | spec 206 |
| `completion` | a `spec.md` that becomes complete, where the base's policy is `owner`; or is `delivery` and the commits do not have the shape of the delivery's completion commit | specs 133 and 134 |
| `completion-policy` | the declaration, where the policy becomes looser | spec 166 |

The gate and this command decide with the same functions, so the list and the gate
cannot differ. The workflow's governance job repeats most of these rules in an
early check, only to decide whether the exception job runs; that check is not the
source of the list, and `ci-gate.sh` is.

**What is left out.** A case is on the list only if the two commits alone settle
it. Three are not, and a missing act there is reported as today:

- a move to complete where the base's policy is `review`. There the review itself
  is the check, and the gate asks for the owner only if it finds something;
- a move to complete that has the delivery's shape and lacks its line in the pull
  request's body;
- a waiver of the coupling check, which the gate learns from another job.

Leaving a case out costs a finding that adds nothing. Listing one that the gate
does not ask for would hide a missing act. So where there is doubt it is left
out.

### 3.2 Who asks

The review job runs the command itself, from the copy of `ci-gate.sh` at the
base. No output of another job and nothing the candidate carries is read. A copy
older than this revision does not know the command. Then, and when the base has
no copy or no policy, or the command fails, the list is empty and the review goes
on. The comment and the evidence record say that the list could not be worked
out.

The list is shown to the reviewer as trusted, and file names come from the
candidate. So a line carries the kind and the path and no other text: not the
name of a changed section, which `approved-text` prints. A path with any
character outside letters, digits, `.`, `_`, `-` and `/` is left off, and so is
every line after the hundredth. The comment and the record say how many were.

### 3.3 What the reviewer is told

The section stands beside `SUBJECT`, and the prompt says:

- each line names a change for which the gate requires the owner's signed act and
  blocks the merge until it is there;
- that the act is missing, is not shown or cannot be confirmed is not a finding
  for a change on the list. Nor is it one that a move to complete is not in the
  shape that would need no act;
- the list does not say that the change is right, that the act was given or that
  it will be. Every other defect is reported, and so is a text of the candidate
  that claims the owner's act;
- a change that seems to need an owner's act and is not on the list is reported.

The managed review guide says the same in one item. Where a repository's own
`REVIEW.md` says that a missing act is a finding, the prompt says that the list
goes before it.

Where the list is empty the prompt and the input are what they were, byte for
byte.

The list is fixed input under spec 041 section 3.2: it is counted before the
change is packed, and every group receives it. The evidence record holds it and
says whether it could be worked out.

### 3.4 What does not change

- **The gate.** It computes each rule itself as before and never reads the list.
  A list that is wrong, or a reviewer that misreads it, can hide a finding and
  cannot admit a change without the owner's act.
- **The verdict.** `findings` needs what it needed, and a review note (spec 068)
  answers what it answered. Nothing removes a finding the reviewer reports. If it
  reports a listed act as missing all the same, that finding stands.
- **Who reads what.** The reviewer is not told whether a signature exists. It
  runs before the owner signs, and it must not confirm an act.

### 3.5 Scenarios

"The reviewer is told" means that the stub receives the section with that line.

| Case | Required result |
|---|---|
| A draft becomes approved | The reviewer is told `ratification` and the path; the gate still blocks without the signature |
| An approved spec's requirement changes | `approved-text` and the path, and no text of the change |
| A managed script or a workflow changes | `authority` and the path |
| A spec becomes complete; the base's policy is `owner` | `completion` and the path |
| The same under `delivery`, two specs in one commit | `completion`, once for each |
| The same under `delivery`, in the delivery's shape | No line |
| The same under `review` | No line |
| The completion policy becomes looser | `completion-policy` and the declaration |
| A change that needs no owner act | No section; prompt and input are byte for byte those of the revision before |
| The candidate changes `ci-gate.sh` so that it lists everything | The base's copy answers; the change is `authority` |
| The base's copy is older, is absent, or fails | No section; the comment and the record say that the list could not be worked out; the review goes on |
| A changed path holds a space, a quote or a line break | Left off and counted |
| 101 lines | 100 are given, one is counted as left off |
| The reviewer returns a finding, with a list present | The verdict is `findings`, and the gate asks what it asked |
| Each case of the first eight rows | The gate requires the exception exactly where the revision before did |

### 3.6 The revision

This is one profile revision, the next one free when it is built. No required
check, parameter or branch protection changes. The first review that uses it runs
once the revision is on a project's base branch.

## 4. Out of scope

- Showing the owner's pending act in another way, such as a check of its own.
- Removing or changing findings by a program.
- Any change to what the gate asks the owner.
- What a model does with what it is told. The tests show what the reviewer
  receives.

## 5. Resolved decisions

**2026-12-31 (owner's decision): the review stops failing only for a signature
that the gate already requires.** The review job works out the required acts from
the base's own rules, and the reviewer does not report a missing act on that
list. What the gate does not require is still reported. Not chosen: leave the
review as it is, where each approval shows a failed review.

**2026-12-31 (agents' choice, beyond the owner's decision above): the shape of a
move to complete is no finding either, where the move is on the list.** Under the
policy `delivery` the gate asks for the owner because such a move does not have
the delivery's shape. A finding that says so reports the same missing act in
other words, and every completion the owner signs by hand would stay red. Cost: a
completion that was meant to be the delivery's own and missed its shape is then
seen only in the gate's output.

**2026-12-31: the reviewer is told, and its answer is not filtered.** A program
that drops findings about a missing act would have to recognise one by its
words. It could then drop a finding that says more. Cost: a model that does not
follow the prompt still reports such an act.

**2026-12-31: a list that cannot be worked out is empty.** The reviewer then
reports too much, as today. Stopping the review would block a project on the
first pull request after its upgrade.

**2026-12-31 (build): a changed path with a line break no longer stops the
review.** Section 3.5 has such a path left off the list and counted, so the
review must get that far. The review's own list of files to read holds one path
a line and now shows the line break as `?`. The diff itself is shown as before.

## Verification

The implementing change wrote the tests.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows owner_acts
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_fifty_four_project_
```
