---
id: "118-hook-measurements-2-1-339"
title: "The hook hold and the hook-failure declaration are measured on Claude Code 2.1.339"
status: approved
implementation: complete
created: "2026-12-07"
summary: >
  Amends specs 080 and 099. The installed and qualified provider is Claude
  Code 2.1.339, and both hook measurements a run that can ask relies on were
  taken on 2.1.337: spec 080's measured hook hold and spec 099 section 3.3's
  hook-failure declaration. On 2.1.339 such a run is refused. Both are
  measured again on 2.1.339 with the product's own capture verbs: the hold
  joins the measured table beside 2.1.337, and the declaration, which names
  the one pinned version, moves to 2.1.339. Each rests on its committed
  capture and a test that reads it.
amends:
  - "080-work-order-and-questions"
  - "099-hook-failure-classes"
extends:
  # The measured-hold table and its test.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The hook-failure declaration and both captures.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The launch's tests of the declared version.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "052-provider-golden-captures"
  - "080-work-order-and-questions"
  - "099-hook-failure-classes"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The measured-hold table holds (\"2.1.339\", 1830) beside (\"2.1.337\", 1830), and every entry is backed by its committed hook-hold capture for that version, verdict held, at that hold; tested by every_measured_hold_is_its_committed_capture and hook_hold_dispatch_refuses_only_an_expiry_no_version_holds."
    anchor: "3-1-the-hook-hold"
  - id: "R-2"
    kind: requirement
    text: "The Claude Code adapter's hookFailure declaration names provider version 2.1.339 and its committed capture, proceeds in all three cases; the 2.1.337 capture stays as evidence, and a run that can ask is admitted on 2.1.339 and refused hook-failure-unmeasured on 2.1.337; tested by hook_failure_is_the_committed_capture and an_attempt_that_can_ask_is_refused_without_a_measured_hook_failure."
    anchor: "3-2-the-hook-failure-declaration"
  - id: "V-1"
    kind: verification
    text: "The table and the declaration each read their committed capture; the launch admits the declared version and refuses 2.1.337; an asking run on a provider reporting 2.1.339 is dispatched and its question answered."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/question.rs"
      - "crates/statecraft-adapter-claude-code/src/capabilities.rs"
      - "crates/statecraft-cli/src/launch.rs"
      - "crates/statecraft-cli/tests/run_startup.rs"
---

# 118: The hook hold and the hook-failure declaration are measured on Claude Code 2.1.339

## 1. Purpose

A run that can ask (spec 080's `ask` mode, or a project with ask paths)
relies on two measurements of the provider version it starts: how long that
version holds a `PreToolUse` hook (spec 080 section 3.6), and what it does
with a gate hook that fails without answering (spec 099 section 3.3). Both
were taken on Claude Code 2.1.337. The installed client is 2.1.339, so such a
run is refused there: its expiry finds no measured hold, and its provider
version is not the one the declaration was captured on.

## 2. Territory

This spec establishes no file. It changes `MEASURED_HOOK_HOLDS` and its tests
in `crates/statecraft-home/src/question.rs`, the declared version and capture
in `crates/statecraft-adapter-claude-code/src/capabilities.rs`, the tests in
`crates/statecraft-cli/` that name the declared version, and adds the two
captures under the adapter's
`testdata/stream/captures/hook-hold/2.1.339/` and
`testdata/stream/captures/hook-failure/2.1.339/`, all under its `extends`
edges.

## 3. Behavior

### 3.1 The hook hold

`provider capture <out-dir> --hook-hold 1830` on 2.1.339 answered `held`: the
call was delivered 1830 seconds after the hook began. The table takes
`("2.1.339", 1830)` beside the 2.1.337 entry, which stays. A test reads each
entry's committed capture and checks its version, its verdict, its hold and
the table entry it states.

### 3.2 The hook-failure declaration

`provider capture <out-dir> --hook-failure` on 2.1.339 answered `proceeds`
for a gate hook that exits non-zero, one ended at its timeout and one that
cannot be started, as on 2.1.337. Spec 099 section 3.3 states the answers
for the adapter's pinned provider version, and the declaration names one, so
it names 2.1.339 and its capture. The 2.1.337 capture stays as evidence. A
run that can ask is admitted on 2.1.339 and refused `hook-failure-unmeasured`
on 2.1.337.

## 4. Out of scope

- Codex, which declares no hook-failure measurement.
- The pre-hook capture of spec 115.

## 5. Resolved decisions

**2026-12-07: re-qualify on 2.1.339, do not downgrade.** The owner's
decision: the installed client is the one the product is measured on. The
declaration moves rather than lists both versions because spec 099 section
3.3 and its declaration type state one pinned version; widening that is a
change to spec 099's requirement, which this spec does not make.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --lib every_measured_hold_is_its_committed_capture
cargo test -p statecraft-home --lib hook_hold_dispatch_refuses_only_an_expiry_no_version_holds
cargo test -p statecraft-adapter-claude-code --lib hook_failure_is_the_committed_capture
cargo test -p statecraft-cli --lib an_attempt_that_can_ask_is_refused_without_a_measured_hook_failure
cargo test -p statecraft-cli --test run_startup question_denied_by_its_operator_is_not_a_refusal_in_the_outcome_or_in_accept
```
