---
id: "106-loop-stop-and-operator"
title: "The loop stops on an attempt that did not complete, and every loop step names its operator"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends spec 083. The first unattended run stopped not-accepted after an
  accept the record gave no grounds for: its attempt had been refused, and
  review show never answered the attempt-not-completed spec 083 already
  requires. That is corrected. And a loop-step intent now names the operator
  who invoked the loop, so each step record alone shows the publishing calls
  were an operator's.
amends:
  - "083-loop-driver"
extends:
  # `attempt-not-completed` placed by the next-word account.
  - { spec: "082-judges-and-decision", unit: { kind: directory, path: "crates/statecraft-review/" }, nature: corrective }
  # The `operator` member of a step intent, set by the driver.
  - { spec: "083-loop-driver", unit: { kind: directory, path: "crates/statecraft-loop/" }, nature: additive }
  # The fold's reading of an intent with and without the member.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # `review show` passes the attempt's outcome; `loop show` reads the name.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
depends_on:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "082-judges-and-decision"
  - "083-loop-driver"
obligations:
  - id: "R-1"
    kind: requirement
    text: "When the latest attempt of a run ended failed, refused, interrupted or cancelled and nothing was delivered for it, review show answers next operator with nextReason attempt-not-completed, ahead of every acceptance and decision word; the loop driver therefore invokes no accept for that attempt and stops operator-required, attempt-not-completed."
    anchor: "3-1-an-attempt-that-did-not-complete"
  - id: "R-2"
    kind: requirement
    text: "Every loop-step intent the driver appends names, as operator, the operator loop run was invoked with, and the intent is durable before the verb is invoked as before."
    anchor: "3-2-the-operator-of-a-step"
  - id: "I-1"
    kind: invariant
    text: "A loop-step intent recorded without operator still folds, with the operator absent and reported as not recorded; no reader supplies a name the record does not hold."
    anchor: "3-3-older-records"
  - id: "R-3"
    kind: requirement
    text: "loop show names an invocation's operator from its loop records, and from its step intents when it closed no iteration."
    anchor: "3-2-the-operator-of-a-step"
  - id: "V-1"
    kind: verification
    text: "A run whose attempt is refused stops the loop operator-required, attempt-not-completed, with no accept step and review show answering that reason; every step intent of an invocation names its operator; an intent without the member reads with none; loop show names the operator of an invocation that closed nothing."
    anchor: "verification"
    inputs:
      - "crates/statecraft-review/src/account.rs"
      - "crates/statecraft-loop/src/record.rs"
      - "crates/statecraft-cli/src/decision.rs"
      - "crates/statecraft-cli/src/loops.rs"
---

# 106: The loop stops on an attempt that did not complete, and every loop step names its operator

## 1. Purpose

The first unattended `loop run` (section 5) began run
`091-provider-qualify`, whose attempt 1 was `refused` at startup admission.
The loop then invoked `accept`, which recorded `not-accepted` with the reason
`attempt-refused`, and stopped `operator-required`, `not-accepted`. The stop
named the step the loop should not have taken, not the state it was in.

Spec 083 section 3.14 already places this state: `next` is `operator`,
`attempt-not-completed`, when the latest attempt ended other than
`completed`, and its section 3.15 lists "a run's attempt ends `refused`" with
exactly that stop. The account that computes `next` never produced the word,
so `review show` answered `accept` for an attempt with no candidate. That
half is a defect against spec 083, corrected here with a regression test.

The second half is a gap. Founding deferral `F-02`'s entry of 2026-12-03
lets `loop run` call the publishing verbs as the acts of the named operator
who invoked it, and spec 083 section 3.6 says each call "is recorded with
that operator and the invocation". The operator is in the `loop` record that
closes an iteration and in the `run` step's argument vector, and nowhere
else: a `land open` or `land arm` step intent names the invocation only, and
an invocation killed before its iteration closed leaves no record of who
started it. Spec 083 section 3.9 does not list the operator among a step
intent's members, so adding it is an amendment.

## 2. Territory

No file is claimed. The account is `crates/statecraft-review/` (spec 082's),
the step intent's shape `crates/statecraft-loop/` (spec 083's), its fold
`crates/statecraft-run/` (spec 003's), and `review show` and `loop show`
`crates/statecraft-cli/` (spec 006's).

## 3. Behavior

### 3.1 An attempt that did not complete

The account of spec 082 section 3.11, as spec 083 section 3.14 amends it,
reads the latest attempt's outcome. When that outcome is `failed`,
`refused`, `interrupted` or `cancelled` and no delivery is recorded for the
attempt, the answer is `operator`, `attempt-not-completed`. It is decided
before the decision in force and the acceptance in force are read: such an
attempt has no candidate to accept, judge or decide, and an acceptance
recorded for it by hand does not make it one.

The loop driver needs no change. Section 3.5 of spec 083 takes `operator`
from `review show` and stops with its `nextReason`, so after a `run` or a
`rework` step whose attempt did not complete it stops `operator-required`,
`attempt-not-completed`, and invokes nothing after the `run`. Its section
3.5 rule 3 already says the driver never calls a retry for such an attempt.

### 3.2 The operator of a step

A loop-step intent gains `operator`: the `<operator>` operand of the `loop
run` that appended it, the same name the invocation's `loop` records and its
`run` steps' `--operator` carry. It is written for every step, the base step
included, in the intent, which is durable before the verb is invoked; the
outcome is joined to its intent by identity and does not repeat it.

`loop show` names an invocation's operator from its `loop` records, as
before, and from the first of its step intents that names one when it closed
no iteration.

### 3.3 Older records

Step intents appended before this spec carry no `operator`. They fold as
before, with the operator absent; `loop show` renders it as not recorded
when no record of the invocation names one. Nothing infers a name for them.

### 3.4 The amended spec

Spec 083 section 3.9's step intent gains the member of section 3.2. No
acceptance command of spec 083 is replaced, so this spec declares no
`amends_verification`.

## 4. Out of scope

- `attempt-unresolved`. `review show` reads the record alone, in which an
  attempt with no outcome is live until a reconciliation says otherwise
  (spec 003 section 3.6.1); `loop run`'s admission refuses such an attempt
  as `live-attempt` before any step.
- The stop's detail, such as `question-expired` for an expired question:
  the stop carries `review show`'s reason word and no detail, as before.
- A completed attempt whose candidate could not be formed: `accept` answers
  it, and the stop `not-accepted` names that answer.

## 5. Resolved decisions

**2026-12-04: the evidence.** `loop show` of this repository, invocation
`loop-1796409262-21007`: step `loop-step-000002` (`run`) exited 1 and step
`loop-step-000003` (`accept`, selected by `accept`) exited 1 with reason
`attempt-refused`; the loop record ended `operator-required`,
`not-accepted`. The step intents carry no operator; the summary line's
`by bartekus` is read from the `loop` record.

**2026-12-04: implementation.** The account's `Situation` gains
`attempt_completed`, and `answer` returns `operator`,
`attempt-not-completed` for `false` once a recorded delivery has answered;
`review show` sets it from the latest attempt's outcome. `StepIntent` gains
`operator`, skipped when absent and defaulted when read, and the driver sets
it from the invocation's operator; `loop show` falls back to it. The
regression test drives `loop run` with the recorded `denied.jsonl` stream;
without the account change it stops `not-accepted` after an `accept` step,
as the live run did.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-review --locked --lib account::tests::attempt_not_completed_
cargo test -p statecraft-run --locked --test loop_record step_operator_
cargo test -p statecraft-cli --locked --test loop_run attempt_not_completed_
cargo test -p statecraft-cli --locked --test loop_run step_operator_
cargo test -p statecraft-cli --locked --test loop_show step_operator_
```
