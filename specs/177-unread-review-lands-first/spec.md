---
id: "177-unread-review-lands-first"
title: "The unread-review rule is setup profile revision 48 and the content-bound owner act is revision 49, so the rule that needs no measurement lands first"
status: approved
implementation: complete
created: "2026-12-22"
summary: >
  Amends specs 169 and 173. Spec 169 names its profile revision 48 and spec
  173 names its own 49, after 169's. 169's implementation waits on an
  owner-run GitHub App measurement; 173 waits on nothing but that order, and
  it closes a gap in which ci-gate is green on a change the AI review never
  read. This spec swaps the two numbers: 173's rule is revision 48, after 47,
  and 169's is revision 49, after 48. Neither rule changes.
amends:
  - "169-github-app-identities"
  - "173-unread-review-blocks"
depends_on:
  - "002-environment-lifecycle"
  - "166-review-completion-value"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Spec 173's rule is revision 48 of github-actions-rust and follows revision 47: spec 173 R-4 and section 3.4 read revision 48 for 49, and a repository at revision 47 keeps its behaviour until it upgrades. The upgrade from 47 changes the text of ci-gate.sh and of no other template beyond the revision and identity they name."
    anchor: "3-1-the-numbers"
  - id: "R-2"
    kind: requirement
    text: "Spec 169's additions are revision 49 and follow revision 48: spec 169 R-5 and section 3.5 rule 3 read revision 49 for 48, and a revision 48 project for a revision 47 project; every other requirement of spec 169 is unchanged."
    anchor: "3-1-the-numbers"
  - id: "V-1"
    kind: verification
    text: "A revision 47 project upgrades to revision 48 in one ordinary plan in which ci-gate.sh is the only template whose text changes beyond the revision and identity, and the rendered revision 48 gate carries spec 173's rule and reads no version 2 owner act."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
---

# 177: The unread-review rule lands before the owner act record

## 1. Purpose

Specs 169 and 173 each name the setup profile revision they become, and
revisions land in order. Spec 169's implementation may not land before the
owner's measurement of a GitHub App on this repository's checks. Spec 173
needs no measurement: it makes `ci-gate` block a pull request whose AI review
was `skipped:oversized` or `skipped:transient` unless the owner's signed
exception admits it. While it waits behind 169, that gap stays open.

## 2. Territory

This spec establishes no file. Spec 173's implementing change carries the
revision constant, the revision's line and the upgrade test under the
`extends` edge it already declares on spec 002's crate; spec 169's does the
same when it lands.

## 3. Behavior

### 3.1 The numbers

| Revision | Carries | Follows |
|---|---|---|
| 48 | spec 173: an unread review needs the owner's signed exception | 47 (spec 166) |
| 49 | spec 169: the version 2 owner act, `governance.approval_app` and the gate job's `checks: read` | 48 |

Where the two specs' titles, summaries, requirements and sections name their
own or each other's revision, they are read with these numbers. A project
moves from 47 to 48 without anything of spec 169, and from 48 to 49 without a
change to spec 173's rule. Spec 169's gate at revision 49 keeps spec 173's
rule.

### 3.2 What does not change

What each revision does, spec 173's rule for every skip class, spec 169's
measurement before its implementation lands, and the rule that a revision
reaches a repository only by an explicit upgrade.

## 4. Out of scope

- Any other revision's number.
- Landing spec 169, which still waits on its measurement.

## 5. Resolved decisions

**2026-12-22 (owner's decision): 173 lands before 169.** The owner approved
landing 173 first and swapping revisions 48 and 49 by a small amending spec.
The owner ratifies this spec by their signature on the pull request that adds
it as `approved`.

## 6. Open for the owner

Nothing.

## Verification

The test is written by spec 173's implementing change.

```verify:cli
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_seven_project_upgrades_to_revision_forty_eight
```
