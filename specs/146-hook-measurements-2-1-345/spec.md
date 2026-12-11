---
id: "146-hook-measurements-2-1-345"
title: "The hook hold, the hook-failure declaration and the pre-hook rejections are measured on Claude Code 2.1.345"
status: approved
implementation: complete
created: "2026-12-10"
summary: >
  Amends specs 080, 099 and 115. The installed provider moved to Claude Code
  2.1.345 on 2026-12-10, and the three hook measurements the product relies
  on were taken on 2.1.341 (spec 137): spec 080's measured hook hold, spec
  099 section 3.3's hook-failure declaration, and spec 115's calls rejected
  before their hooks. All three are measured again on 2.1.345 with the
  product's own capture verbs: the hold joins the measured table, the
  declaration, which names the one pinned version, moves to 2.1.345, and
  2.1.345 is listed beside 2.1.339, 2.1.340 and 2.1.341 for the pre-hook
  exemption. Each rests on its committed capture and a test that reads it.
amends:
  - "080-work-order-and-questions"
  - "099-hook-failure-classes"
  - "115-pre-hook-rejected-calls"
extends:
  # The measured-hold table and its test; the exemption's test of an
  # unlisted version.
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
  - "118-hook-measurements-2-1-339"
  - "136-hook-measurements-2-1-340"
  - "137-hook-measurements-2-1-341"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The measured-hold table holds (\"2.1.345\", 1830) beside the 2.1.337, 2.1.339, 2.1.340 and 2.1.341 entries, and every entry is backed by its committed hook-hold capture for that version, verdict held, at that hold; tested by every_measured_hold_is_its_committed_capture and hook_hold_dispatch_refuses_only_an_expiry_no_version_holds."
    anchor: "3-1-the-hook-hold"
  - id: "R-2"
    kind: requirement
    text: "The Claude Code adapter's hookFailure declaration names provider version 2.1.345 and its committed capture, proceeds in all three cases; the 2.1.337, 2.1.339, 2.1.340 and 2.1.341 captures stay as evidence, and a run that can ask is admitted on 2.1.345 and refused hook-failure-unmeasured on 2.1.341; tested by hook_failure_is_the_committed_capture and an_attempt_that_can_ask_is_refused_without_a_measured_hook_failure."
    anchor: "3-2-the-hook-failure-declaration"
  - id: "R-3"
    kind: requirement
    text: "The adapter's pre-hook rules list 2.1.345 beside 2.1.339, 2.1.340 and 2.1.341, each naming its own committed capture, in which every listed shape's call had no hook run and no effect; a version no rule lists exempts nothing; tested by each_listed_version_rests_on_a_capture_showing_no_hook_and_no_effect, the_pre_hook_captures_agree_with_their_streams_and_hook_logs and the_captured_rejections_are_exempted_on_the_listed_version_only."
    anchor: "3-3-the-pre-hook-rejections"
  - id: "V-1"
    kind: verification
    text: "The table, the declaration and each pre-hook rule read their committed capture; the launch admits the declared version and refuses 2.1.341; an asking run on a provider reporting 2.1.345 is dispatched and its question answered."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/question.rs"
      - "crates/statecraft-home/tests/pre_hook_rejected.rs"
      - "crates/statecraft-adapter-claude-code/src/capabilities.rs"
      - "crates/statecraft-adapter-claude-code/tests/pre_hook_capture.rs"
      - "crates/statecraft-cli/src/launch.rs"
      - "crates/statecraft-cli/tests/run_startup.rs"
---

# 146: The hook hold, the hook-failure declaration and the pre-hook rejections are measured on Claude Code 2.1.345

## 1. Purpose

The installed client moved to Claude Code 2.1.345 on 2026-12-10, a day after
spec 137 measured 2.1.341. On 2.1.345 a run that can ask is refused (its
expiry finds no measured hold, and its provider version is not the one the
hook-failure declaration was captured on), and a call the provider rejects
before its hooks refuses the attempt as `gate-bypassed` where on 2.1.339,
2.1.340 and 2.1.341 it is exempted. This spec repeats the three measurements
on 2.1.345, as spec 137 did on 2.1.341.

## 2. Territory

This spec establishes no file. It changes `MEASURED_HOOK_HOLDS` and its tests
in `crates/statecraft-home/src/question.rs`, the unlisted versions named in
`crates/statecraft-home/tests/pre_hook_rejected.rs`, the declared version,
its capture and `PRE_HOOK_RULES` in
`crates/statecraft-adapter-claude-code/src/capabilities.rs`, the adapter's
`tests/pre_hook_capture.rs`, the tests in `crates/statecraft-cli/` that name
the declared version, and adds the three captures under the adapter's
`testdata/stream/captures/hook-hold/2.1.345/`,
`testdata/stream/captures/hook-failure/2.1.345/` and
`testdata/stream/captures/pre-hook/2.1.345/`, all under its `extends` edges.

## 3. Behavior

### 3.1 The hook hold

`provider capture <out-dir> --hook-hold 1830` on 2.1.345 answered `held`: the
call was delivered 1830 seconds after the hook began. The table takes
`("2.1.345", 1830)` beside the 2.1.337, 2.1.339, 2.1.340 and 2.1.341
entries, which stay. The test of spec 118 reads each entry's committed
capture and checks its version, its verdict, its hold and the table entry it
states.

### 3.2 The hook-failure declaration

`provider capture <out-dir> --hook-failure` on 2.1.345 answered `proceeds`
for a gate hook that exits non-zero, one ended at its timeout and one that
cannot be started, as on 2.1.337, 2.1.339, 2.1.340 and 2.1.341. Spec 099
section 3.3 states the answers for the adapter's pinned provider version,
and the declaration names one, so it names 2.1.345 and its capture. The
earlier captures stay as evidence. A run that can ask is admitted on 2.1.345
and refused `hook-failure-unmeasured` on 2.1.341.

### 3.3 The pre-hook rejections

`provider capture <out-dir> --pre-hook` on 2.1.345 measured all four cases.
The three rejected calls (an unknown tool, an input that does not parse, a
`Bash` call blocked at validation) each show no hook log line and no effect,
with the error class, the error line and the provider notes spec 115 section
3.1 requires of each shape; the forged control shows both a hook run and an
effect. Apart from identifiers, times and the version, the summary is the
2.1.341 one. Spec 115 section 5 has a later version listed by an amendment
citing its capture: this is that amendment. `PRE_HOOK_RULES` lists 2.1.345
beside 2.1.339, 2.1.340 and 2.1.341, each rule naming its own capture, with
the same three shapes. A version no rule lists exempts nothing: 2.1.342 to
2.1.344 were never measured and are not listed.

## 4. Out of scope

- Codex, which declares no hook measurement.
- The tool classes of spec 089, measured on 2.1.336.
- Widening spec 099's declaration to more than one version.
- Whether the client's automatic update stays on. A copy of each measured
  client is kept outside this repository, so a run can use a measured
  version whatever is installed.

## 5. Resolved decisions

**2026-12-10: measure 2.1.345, do not downgrade.** The owner's decision of
2026-12-09 (spec 137 section 5): the product follows the latest client and
is measured again when it moves. The captures carry 2026-12-11, their date
in UTC.

**2026-12-10: the hold and the exemption list, the declaration moves.** As
spec 137 section 5: the hold table and the pre-hook rules are lists by their
own specs (spec 080 section 3.6, spec 115 section 5), so 2.1.345 joins them
and the earlier entries stay. The hook-failure declaration names one pinned
version (spec 099 section 3.3), so it moves.

**2026-12-10: the golden streams.** `provider capture` on 2.1.345 wrote the
five scenarios, `provider compare` matched each against the corpus with no
differing field, and `provider qualify` recorded 2.1.345 as qualified for
the adapter. The corpus is unchanged, so those captures are not committed
here.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --lib every_measured_hold_is_its_committed_capture
cargo test -p statecraft-home --lib hook_hold_dispatch_refuses_only_an_expiry_no_version_holds
cargo test -p statecraft-home --test pre_hook_rejected the_captured_rejections_are_exempted_on_the_listed_version_only
cargo test -p statecraft-adapter-claude-code --lib hook_failure_is_the_committed_capture
cargo test -p statecraft-adapter-claude-code --test pre_hook_capture
cargo test -p statecraft-cli --lib an_attempt_that_can_ask_is_refused_without_a_measured_hook_failure
cargo test -p statecraft-cli --test run_startup question_denied_by_its_operator_is_not_a_refusal_in_the_outcome_or_in_accept
```
