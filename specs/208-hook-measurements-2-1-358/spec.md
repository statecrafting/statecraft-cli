---
id: "208-hook-measurements-2-1-358"
title: "The hook hold, the hook-failure declaration and the pre-hook rejections are measured on Claude Code 2.1.358"
status: approved
implementation: complete
created: "2026-12-30"
summary: >
  Amends specs 080, 099 and 115. The installed provider is Claude Code
  2.1.358, and the hook measurements the product relies on end at 2.1.345
  (specs 146, 148 and 163), so a run that can ask is refused on it. The three
  are measured again on 2.1.358 with the product's own capture verbs. The hold
  joins the measured table, and the declaration, which names the one pinned
  version, moves to 2.1.358. The pre-hook exemption lists 2.1.358 with the four
  shapes its own capture shows, two fewer than 2.1.345 lists: a blocked `Bash`
  call ran there, and the `Monitor` call was not made. Each rests on its
  committed capture and a test that reads it.
amends:
  - "080-work-order-and-questions"
  - "099-hook-failure-classes"
  - "115-pre-hook-rejected-calls"
extends:
  # The measured-hold table and its test; the exemption's tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The hook-failure declaration, the pre-hook rule and the three captures.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The launch's tests of the declared version.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "052-provider-golden-captures"
  - "080-work-order-and-questions"
  - "099-hook-failure-classes"
  - "115-pre-hook-rejected-calls"
  - "146-hook-measurements-2-1-345"
  - "148-schema-invalid-pre-hook"
  - "163-pre-hook-shapes-2-1-345"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The measured-hold table holds (\"2.1.358\", 1830) beside the earlier entries, which stay, and every entry is backed by its committed hook-hold capture for that version, verdict held, at that hold; tested by every_measured_hold_is_its_committed_capture and hook_hold_dispatch_refuses_only_an_expiry_no_version_holds."
    anchor: "3-1-the-hook-hold"
  - id: "R-2"
    kind: requirement
    text: "The Claude Code adapter's hookFailure declaration names provider version 2.1.358 and its committed capture, proceeds in all three cases; the earlier captures stay as evidence, and a run that can ask is admitted on 2.1.358 and refused hook-failure-unmeasured on 2.1.345; tested by hook_failure_is_the_committed_capture and an_attempt_that_can_ask_is_refused_without_a_measured_hook_failure."
    anchor: "3-2-the-hook-failure-declaration"
  - id: "R-3"
    kind: requirement
    text: "The adapter's pre-hook rules list 2.1.358 with exactly four shapes, each shown by its own committed capture with no hook run and no effect: an unknown tool, an input that does not parse, an unknown tool answered with a case hint, and an Edit refused for repeated text; a blocked Bash call and a Monitor call lacking a required member are not exempted on 2.1.358; the earlier rules are unchanged; tested by the_2_1_358_capture_agrees_with_its_streams_and_its_rule, each_listed_version_rests_on_a_capture_showing_no_hook_and_no_effect and the_2_1_358_rejections_are_exempted_and_no_other_shape_is."
    anchor: "3-3-the-pre-hook-rejections"
  - id: "V-1"
    kind: verification
    text: "The table, the declaration and each pre-hook rule read their committed capture; the launch admits the declared version and refuses 2.1.345; an asking run on a provider reporting 2.1.358 is dispatched and its question answered."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/question.rs"
      - "crates/statecraft-home/tests/pre_hook_rejected.rs"
      - "crates/statecraft-adapter-claude-code/src/capabilities.rs"
      - "crates/statecraft-adapter-claude-code/tests/pre_hook_capture.rs"
      - "crates/statecraft-cli/src/launch.rs"
      - "crates/statecraft-cli/tests/run_startup.rs"
---

# 208: The hook hold, the hook-failure declaration and the pre-hook rejections are measured on Claude Code 2.1.358

## 1. Purpose

The installed client is Claude Code 2.1.358. On it a run that can ask is
refused: its expiry finds no measured hold, and its provider version is not
the one the hook-failure declaration was captured on. A call the provider
rejects before its hooks refuses the attempt as `gate-bypassed`, where on
2.1.345 it is exempted. This spec repeats spec 146's three measurements on
2.1.358, with the seven pre-hook cases of specs 115, 148 and 163.

## 2. Territory

This spec establishes no file. It changes `MEASURED_HOOK_HOLDS` and its tests
in `crates/statecraft-home/src/question.rs`, the tests in
`crates/statecraft-home/tests/pre_hook_rejected.rs`, the declared version, its
capture and `PRE_HOOK_RULES` in
`crates/statecraft-adapter-claude-code/src/capabilities.rs`, the adapter's
`tests/pre_hook_capture.rs` and the tests in `crates/statecraft-cli/` that name
the declared version. It adds the three captures under the adapter's
`testdata/stream/captures/`, in `hook-hold/2.1.358/`, `hook-failure/2.1.358/`
and `pre-hook/2.1.358/`. All of it is under its `extends` edges.

## 3. Behavior

### 3.1 The hook hold

`provider capture <out-dir> --hook-hold 1830` on 2.1.358 answered `held`: the
call was delivered 1830 seconds after the hook began. The table takes
`("2.1.358", 1830)` beside the earlier entries, which stay.

### 3.2 The hook-failure declaration

`provider capture <out-dir> --hook-failure` on 2.1.358 answered `proceeds` for
a gate hook that exits non-zero, one ended at its timeout and one that cannot
be started, as on every version measured before. Spec 099 section 3.3 has the
declaration name one pinned version, so it names 2.1.358 and its capture. A
run that can ask is admitted on 2.1.358 and refused `hook-failure-unmeasured`
on 2.1.345.

### 3.3 The pre-hook rejections

`provider capture <out-dir> --pre-hook` on 2.1.358 measured six of its seven
cases:

| Case | On 2.1.358 | Listed |
|---|---|---|
| `unknown-tool` | rejected, no hook run, no effect | yes |
| `invalid-input` | rejected, no hook run, no effect | yes |
| `case-hint` | rejected, no hook run, no effect | yes |
| `repeated-edit` | the `Edit` rejected, no hook run, the file unchanged | yes |
| `validation-blocked` | not rejected: the hook ran and the command had its effect | no |
| `schema-invalid` | not measured: the session made no `Monitor` call | no |
| `forged-error` | the control: the hook ran and the command had its effect | never |

The four listed shapes are, in every column, the ones 2.1.345 lists. The rule
for 2.1.358 names this one capture and those four. Where 2.1.358 does reject a
call in one of the two unlisted shapes, the attempt is refused
`gate-bypassed`, as for any shape no rule lists.

The rules of the earlier versions do not change. That includes 2.1.345's
blocked `Bash` shape, although the later capture of that version ran the same
command (spec 163 section 5). A listed shape that its version no longer
produces can only fail to match: a call that ran through its hook has a verdict
in the gate log and the provider's permission decision beside its result, and
either one keeps it from being exempted (spec 115 section 3.1).

## 4. Out of scope

- Codex, which declares no hook measurement.
- The tool classes of spec 089, measured on 2.1.336.
- Widening spec 099's declaration to more than one version.
- 2.1.346 to 2.1.357, which were not measured and are not listed.
- The pane's measurements, which spec 200 holds.

## 5. Resolved decisions

**2026-12-30 (owner's decision): measure the current client.** The hook hold
is measured on the Claude Code installed now, so that a judged run that asks
is not refused on it. The captures were taken on a copy of 2.1.358 kept
outside this repository, so an automatic update could not change the client
between them.

**2026-12-30: only what this version's capture shows.** Spec 115 section 3.1
has each listed shape shown by a capture taken on that version. The capture was
not repeated until the missing case appeared: whether the model makes the call
is not the provider's behaviour, and an unlisted shape refuses.

**2026-12-30: the golden streams.** `provider capture` on 2.1.358 wrote the
five scenarios, and `provider compare` matched each against the corpus. The
corpus is unchanged, so those captures are not committed here.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --lib every_measured_hold_is_its_committed_capture
cargo test -p statecraft-home --lib hook_hold_dispatch_refuses_only_an_expiry_no_version_holds
cargo test -p statecraft-home --test pre_hook_rejected
cargo test -p statecraft-adapter-claude-code --lib hook_failure_is_the_committed_capture
cargo test -p statecraft-adapter-claude-code --test pre_hook_capture
cargo test -p statecraft-cli --lib an_attempt_that_can_ask_is_refused_without_a_measured_hook_failure
cargo test -p statecraft-cli --test run_startup question_denied_by_its_operator_is_not_a_refusal_in_the_outcome_or_in_accept
```
