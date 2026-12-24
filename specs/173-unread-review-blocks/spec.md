---
id: "173-unread-review-blocks"
title: "Setup profile revision 49: a pull request the AI review never read, oversized or transient, blocks ci-gate unless the owner's signed exception admits it"
status: approved
implementation: pending
created: "2026-12-19"
summary: >
  Amends specs 002, 017 and 061. Under revision 47 ci-gate's required-review
  rule accepts skipped:oversized and skipped:transient as review results, and
  outside a release candidate the owner exception is inapplicable to a skip,
  so ci-gate is green on a pull request the AI review never read. Any merge
  rule that reads only ci-gate (branch protection, the merge queue, a person)
  then treats an unread change as reviewed. Revision 49 blocks both skips
  unless the head carries the owner's signed exception, the act spec 119
  already verifies; skipped:draft, skipped:fork and skipped:dependabot keep
  their rules. This tightens a control.
amends:
  - "002-environment-lifecycle"
  - "017-ai-review-diff-cap"
  - "061-review-call-stall"
extends:
  # The ci-gate template, the revision and its line, and their tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "119-signed-owner-exception"
  - "166-review-completion-value"
obligations:
  - id: "R-1"
    kind: requirement
    text: "On a pull request, a review result of skipped:oversized or skipped:transient makes the owner exception required, as findings not answered do: ci-gate blocks unless the exception was approved for the run and the head carries the owner's signature spec 119 verifies. The block names the skip's class and, for skipped:transient, that a re-run of the review job is the first remedy."
    anchor: "3-1-the-rule"
  - id: "R-2"
    kind: requirement
    text: "In the merge queue, a recorded review of skipped:oversized or skipped:transient admits the entry only when the pull request's recorded owner exception ended success, for every entry and not only a release candidate."
    anchor: "3-2-the-merge-queue"
  - id: "R-3"
    kind: requirement
    text: "skipped:draft, skipped:fork and skipped:dependabot keep their revision-47 rules unchanged, and a release candidate's rule for every skip is unchanged."
    anchor: "3-3-what-does-not-change"
  - id: "R-4"
    kind: requirement
    text: "The rule is revision 49 of github-actions-rust, rendered by setup and adopted by an explicit upgrade; a repository at revision 47 or 48 keeps its behaviour until it upgrades."
    anchor: "3-4-the-revision"
  - id: "V-1"
    kind: verification
    text: "The rendered gate blocks a pull request whose review is skipped:oversized or skipped:transient with no exception, and with an approved but unsigned exception; passes it with the signed exception; passes skipped:draft, skipped:fork and skipped:dependabot as revision 47 does; and in the merge queue blocks a recorded oversized or transient skip whose exception did not end success."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
---

# 173: A pull request the AI review never read blocks ci-gate

## 1. Purpose

Revision 47's `ci-gate.sh` reads the review result under the
`required-review` rule and accepts `skipped:oversized` and
`skipped:transient` beside `findings` and `no-findings`. Outside a release
candidate the `owner-exception` rule maps every `skipped:*` result to
`inapplicable`. A pull request the AI review never read therefore passes
ci-gate with no act by anyone, in two cases:

- **Oversized.** The added lines exceed the cap (spec 017, at most 20000).
  Spec 017 section 3.3 already says "a green aggregate gate does not assert
  that substantive review occurred" and leaves the rule as it was.
- **Transient.** The review call failed or stalled on its retry (spec 061).
  This needs no unusual pull request: a provider outage is enough.

The sessions that land changes here check the verdict word, and `review
status` answers a skip with exit 1 (spec 062), so nothing merged this way.
A merge rule that reads only ci-gate does not: branch protection, the merge
queue and a person looking at the check all read green as reviewed. This
spec makes ci-gate say what those readers assume.

## 2. Territory

The `ci-gate.sh` template of the `github-actions-rust` profile, the
revision constant and its line, and their tests, in
`crates/statecraft-home/` (spec 002's unit). No new verb, input or file.

## 3. Behaviour

### 3.1 The rule

On a `pull_request` event, `skipped:oversized` and `skipped:transient`
join unanswered `findings` as review results that make the owner exception
required. ci-gate blocks unless the `review-exception` job ended `success`
for the run and the head carries the owner's signature (spec 119), the
same act that admits an authority change or a ratification. The block
message names the class. For `skipped:transient` it adds that re-running
the review job is the remedy to try first: a re-run that reviews the head
supersedes the skip (spec 062 section 3.2, which review counts), and the
exception is for a review that keeps failing.

### 3.2 The merge queue

The `recorded-review` branch admits a recorded `skipped:oversized` or
`skipped:transient` only when the recorded exception ended `success`, for
every entry. Revision 47 asked this of a release candidate only.

### 3.3 What does not change

`skipped:draft` (the gate does not run a draft to merge), `skipped:fork`
(a fork's head cannot reach the review's secrets) and `skipped:dependabot`
keep their rules. A release candidate's rule for every skip, the findings
and answered-findings rules (spec 068), the completion rules (specs 133
and 166) and `review status` are unchanged.

### 3.4 The revision

Revision 49, after spec 169's revision 48. It is rendered by `setup` and
reaches a repository through `env upgrade`, as every revision does.

## 4. Out of scope

- Splitting an oversized pull request; spec 024 and the delivery rules
  already ask for small pull requests.
- An automatic re-run of a transient review inside ci-gate; the gate reads
  results and starts nothing.

## 5. Resolved decisions

**2026-12-19: why the owner exception and not a new act.** A skip is
an unread change, and the gate already has one act for admitting a change
the review did not clear: the signed owner exception (spec 119). Reusing
it keeps one admitting path for every reason the owner decides, and needs
no new job, input or verifier. Specs 017 and 061 introduced the two classes
and left the gate's reading as it was, and spec 062 section 3.5 kept it;
this spec is where that reading changes.

**2026-12-19 (owner's ratification): the open items as recommended.**
The owner ratifies this spec by their signature on the pull request that
sets `status: approved`, taking each item of section 6 as recommended.
Item 1: tighten (section 3.1). Item 2: a transient skip blocks and the
exception admits a review that keeps failing; there is no admission after
a second transient result.

**2026-12-19 (implementation): where the rule sits in the gate.** The two
skips join unanswered findings in the `owner-exception` rule, so an
approved exception there also sets the signature requirement spec 119 adds,
and an unapproved one blocks before any signature is read. In the queue the
recorded skip is judged as a recorded unanswered finding is, and the
recorded exception, when it ended success, is verified again by the
signature over its pull request, as every recorded exception is. The tests
are the `an_unread_review_` cases of `setup_workflows` and the revision 47
to 48 upgrade case of `setup_upgrade`: the rule is built as revision 48,
because spec 177 (the owner's decision of 2026-12-22) lands it before spec
169 and gives it that number.

**2026-12-24 (implementation): revision 48 kept as a fixture.** Six of
revision 48's template bodies are copied byte for byte from main at
998bc223, under `tests/support/profile-r48/`, for the upgrade tests of a
later revision, as specs 076 and 086 record for earlier ones.

## 6. Open for the owner

Each item is closed by the owner's ratification (section 5) as its
recommendation reads; each is kept as a numbered item so references to it
hold.

1. **Tighten the rule.** Closed: both skips block unless the signed owner
   exception admits the head (section 3.1). This tightens a control.
2. **Transient before the exception.** Closed: a transient skip blocks,
   naming a re-run as the first remedy, and no count of transient results
   admits a head without the exception.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows an_unread_review_
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_seven_project_upgrades_to_revision_forty_eight
```
