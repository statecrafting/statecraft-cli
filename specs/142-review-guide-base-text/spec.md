---
id: "142-review-guide-base-text"
title: "Setup profile revision 42: the managed review guide says the base text of a changed file is not evidence against the change"
status: approved
implementation: in-progress
created: "2026-12-10"
summary: >
  Amends spec 056. On an adopter's README rewrite the AI review reported, as
  a medium correctness finding, that the new text says the crates are
  published, because the base README said nothing was. The base README was
  the stale text being replaced, and a medium finding costs an owner
  exception. Revision 42 adds two rules to the reviewer's contract in the
  managed .statecraft/REVIEW.md: the base text of a file the change rewrites
  is the thing under change, not evidence against it; and a factual claim
  about state outside the repository, such as what a registry or a release
  holds, is reported as a defect only with evidence beyond the diff, and
  otherwise as a low question in the category other.
amends:
  - "056-review-guide"
extends:
  # The guide template's two rules, the revision and its obligation line,
  # and the tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "056-review-guide"
  - "068-finding-severity"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The managed .statecraft/REVIEW.md of revision 42 carries, in the reviewer's contract, a rule that the base text of a file under change is the text being replaced and is never by itself evidence that the change is wrong."
    anchor: "3-1-the-base-text-is-not-evidence"
  - id: "R-2"
    kind: requirement
    text: "It carries a rule that a claim about state outside the repository (a registry, a release, a hosted service, another repository) is reported at medium or high severity only when the supplied evidence beyond the diff contradicts it, and otherwise at most as a low finding in the category other, worded as a question."
    anchor: "3-2-claims-about-external-state"
  - id: "R-3"
    kind: requirement
    text: "Every plan carries a revision 42 line among its obligations; a revision 41 project upgrades in one ordinary plan in which .statecraft/REVIEW.md is the only template whose text changes beyond the revision and identity it names; the review's context, budget, severities and the gate are unchanged."
    anchor: "3-3-the-revision-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "The rendered revision 42 guide carries both rules in its contract and stays within spec 041's context budget; a revision 41 project upgrades with only the guide's text, the workflow's revision and identity and the policy changing."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/profiles/github-actions-rust/REVIEW.md"
      - "crates/statecraft-home/src/setup.rs"
---

# 142: Setup profile revision 42: the base text of a changed file is not evidence against the change

## 1. Purpose

Spec 056 delivers the reviewer's contract as the managed
`.statecraft/REVIEW.md`. Its rule 5 already says a source that was not
supplied does not by itself show that a citation is wrong. It says nothing
about the one source the review always has: the base copy of a file the
change rewrites.

Issue #437 item 5 (statecrafting/rustev#585): a README rewrite said the
crates are published. The review read the base README, which said nothing
was published, and reported a medium correctness finding. The base README
was the stale text the change replaced, and the release was on crates.io and
npm. A medium finding needs the owner exception (spec 068), so a docs-only
correction cost an owner approval.

## 2. Territory

This spec establishes no file. It changes the template
`crates/statecraft-home/profiles/github-actions-rust/REVIEW.md`, the
revision and its obligation line in `crates/statecraft-home/src/setup.rs`,
and the tests under `crates/statecraft-home/tests/`. The implementing change
declares its additive `extends` edge on `crates/statecraft-home/`; a draft
declares none. This repository's own `REVIEW.md` (spec 056 section 3.4) is
not changed.

## 3. Behavior

### 3.1 The base text is not evidence

The reviewer's contract gains a rule after rule 5, in substance:

> **The base text of a changed file is what the change replaces.** When a
> change rewrites a document, a configuration or a comment, the base copy is
> the subject of the change, not a source of truth about it. That the new
> text disagrees with the old is what a rewrite is; it is a finding only
> when other supplied evidence (another file, a rule in the governance
> context, the change's own text) shows the new text is wrong.

### 3.2 Claims about external state

And a second rule:

> **A claim about the world outside the repository needs evidence from
> outside the diff.** A change may state what a registry holds, which
> release exists, what a hosted service does or what another repository
> contains. Report such a claim at `medium` or `high` only when supplied
> evidence beyond the diff contradicts it. Otherwise, if it is worth
> raising, report it as a `low` finding in the category `other`, worded as a
> question.

`low` and `other` are spec 068's words: a finding of that severity and
category, answered in the body, passes `ci-gate` without the owner
exception. The rule does not lower any finding about the repository's own
content, and does not touch the categories `security`, `authority` or
`ratification`.

### 3.3 The revision and the upgrade

The guide is the only template whose text changes. The profile becomes
revision 42 with a new identity, every plan carries an obligation line for
it, and a revision 41 project upgrades in one ordinary plan that rewrites
`.statecraft/REVIEW.md` and the files that name the revision and identity;
a second plan writes nothing. The guide still counts whole against spec
041's context budget. The review's prompt, severities and verdict rule, and
`ci-gate`, are unchanged.

## 4. Out of scope

- Fetching registries or releases during the review to check a claim.
- Changes to this repository's own `REVIEW.md`.
- Any change to how a finding blocks.

## 5. Resolved decisions

**2026-12-10 (owner's decision): issue #437 item 5, in the managed guide.**
The base text of a file under change is not evidence against the change; a
factual claim about external state is flagged only with evidence beyond the
diff, and otherwise at low severity. The owner confirmed the recommendation
in session on 2026-12-10.

**2026-12-10: low and other, together.** Spec 068 passes an answered finding
without the exception only when it is `low` and `other`. A `low`
`correctness` finding would still cost the owner approval the decision is
meant to save, so the guide names both.

**2026-12-11: choices of the implementation.** The design was silent on
each; none changes a requirement.

- The two rules are rules 6 and 7 of the contract, in the words of sections
  3.1 and 3.2. Rule 7 ends with one sentence more, taken from section 3.2's
  last paragraph: it lowers no finding about the repository's own content
  and none in the categories `security`, `authority` or `ratification`. The
  reviewer reads the guide and not this spec, so the limit is stated where
  it is read.
- The budget test counts the guide whole, at three bytes a token, against a
  quarter of the smallest `review.context_tokens` a project may declare.

## 6. Open for the owner

None.

## Verification

Each line is one command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-home --locked --test setup_upgrade the_review_guide_says_the_base_text_is_not_evidence
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_one_project_upgrades_to_revision_forty_two
```
