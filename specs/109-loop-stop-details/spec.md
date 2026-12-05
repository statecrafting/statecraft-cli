---
id: "109-loop-stop-details"
title: "A loop stop names the expired question and the acceptance reason, a run step names its last record, and attempt-unresolved is withdrawn"
status: approved
implementation: complete
created: "2026-12-05"
summary: >
  Amends spec 083. Spec 106 left four gaps in the loop driver's records.
  The nextReason word attempt-unresolved is produced by nothing and is
  withdrawn: an attempt with an intent and no outcome stops loop run at
  admission as live-attempt, and nowhere else. A stop for an attempt ended by
  an expired question names question-expired and the question, as spec 083
  section 3.15 already requires. A not-accepted stop names the acceptance in
  force's word and reason. And a run step's outcome names the last record
  about the run it started, where it named none.
amends:
  - "083-loop-driver"
extends:
  # The operator stop carries the account's detail; the run step's outcome
  # names the run the step started.
  - { spec: "083-loop-driver", unit: { kind: directory, path: "crates/statecraft-loop/" }, nature: corrective }
  # The loop's world reads the detail from the record; `loop show` prints it.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
  # The account's closed set of reasons says the word is withdrawn.
  - { spec: "082-judges-and-decision", unit: { kind: directory, path: "crates/statecraft-review/" }, nature: corrective }
  # The question desk's description of when it has work.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
depends_on:
  - "006-command-surface"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "106-loop-stop-and-operator"
obligations:
  - id: "R-1"
    kind: requirement
    text: "attempt-unresolved is not a nextReason word: review show never answers it and no loop stop carries it; an attempt with an intent and no outcome stops loop run at admission as refused, live-attempt, as spec 083 section 3.3 already says."
    anchor: "3-1-attempt-unresolved-is-withdrawn"
  - id: "R-2"
    kind: requirement
    text: "When loop run stops operator-required, attempt-not-completed, and the run's latest attempt ended interrupted with a question recorded expired because its expiry passed, the stop's detail is question-expired followed by that question's identity; the loop record's ending holds the same detail and loop show prints it."
    anchor: "3-2-an-expired-question"
  - id: "R-3"
    kind: requirement
    text: "When loop run stops operator-required, not-accepted, the stop's detail is the acceptance in force's word followed by its recorded reason word where the record holds one."
    anchor: "3-3-the-acceptance-reason"
  - id: "R-4"
    kind: requirement
    text: "The outcome of a run step names as lastRecord the last record about the run that step started, read after the step; it is null only when the step left no run for the spec."
    anchor: "3-4-the-last-record-of-a-run-step"
  - id: "I-1"
    kind: invariant
    text: "Each detail is read from records specs 080 and 082 already write; no record kind is added, review show's answer is unchanged, and no detail is inferred where the record holds none."
    anchor: "3-5-what-is-read"
  - id: "V-1"
    kind: verification
    text: "A loop over an interrupted attempt stops with no question detail, then with none for a question expired because its attempt ended, then with question-expired naming the question whose expiry passed, and loop show prints it; a failed suite stops not-accepted with the acceptance's word and reason; the run step's outcome names the run's last record; the driver carries the account's detail onto the operator stop and no reason list names attempt-unresolved."
    anchor: "verification"
    inputs:
      - "crates/statecraft-loop/src/driver.rs"
      - "crates/statecraft-cli/src/loop_run.rs"
      - "crates/statecraft-cli/src/loops.rs"
---

# 109: A loop stop names the expired question and the acceptance reason, a run step names its last record, and attempt-unresolved is withdrawn

## 1. Purpose

Spec 106 corrected the loop's stop for an attempt that did not complete and
named, in its section 4, what it left alone. Reading the driver against
spec 083 after it leaves four gaps in what the loop's records say:

1. Spec 083 section 3.14 adds `attempt-unresolved` to `nextReason`, "the
   latest attempt has an intent and no outcome". No code produces it, and
   none can honestly: `review show` reads the record alone, in which a
   running attempt and one whose supervisor died look the same (spec 003
   section 3.6.1), and `loop run` refuses both as `live-attempt` at
   admission (spec 083 section 3.3) before it reads any `next`.
2. Spec 083 section 3.15 says an expired question stops the loop
   `operator-required`, `attempt-not-completed`, "the detail naming
   `question-expired`". The stop carries no detail, so `loop show` cannot
   tell it from any other interrupted attempt.
3. A `not-accepted` stop carries no detail either. Spec 083 section 3.8 says
   a stop carries "the detail the verb that caused it returned", but this
   stop is selected by `review show`'s `next`, not by a verb's exit, and the
   acceptance record's reason word (spec 082 section 3.5, for example
   `attempt-refused` or `no-candidate`) is not repeated in it.
4. The outcome of the `run` step records `lastRecord: null`. Spec 083
   section 3.9 says the outcome holds "the last record about that run in the
   chain after the step: the record the step produced". The driver read it
   for the run the iteration named before the step, which for a `run` step
   is `none`.

Gaps 2 and 4 are defects against spec 083 as written. Gaps 1 and 3 change
what spec 083 requires, so this is an amendment.

## 2. Territory

No file is claimed. The driver is `crates/statecraft-loop/` (spec 083's),
its world and `loop show` `crates/statecraft-cli/` (spec 006's), the
account's reason set `crates/statecraft-review/` (spec 082's), and the
question desk `crates/statecraft-home/` (spec 002's).

## 3. Behavior

### 3.1 `attempt-unresolved` is withdrawn

Spec 083 section 3.14's `nextReason` table loses its `attempt-unresolved`
row. `review show` never answered it, and no loop stop carries it.

The state it named still stops the loop, at the one place the loop can see
it: an attempt with an intent and no outcome, live or unresolved, is refused
at admission as `refused`, `live-attempt` (spec 083 section 3.3), and
reconciling it is an operator's act (spec 003 section 3.6.1). Inside an
invocation the loop never reads `next` over such an attempt: the `run` and
`rework` steps supervise the attempt they start in the same process, so the
step returns after its outcome is written, or the invocation ends with it.

### 3.2 An expired question

When the loop stops `operator-required`, `attempt-not-completed`, it reads
the run's latest attempt and the questions recorded for it (spec 080
section 3.4). If that attempt ended `interrupted` and one of its questions
is recorded `expired` with the cause `expiry-passed` (spec 080 section 3.6),
the stop's detail is

```text
question-expired: <question-id>
```

using the guard word spec 080 section 3.6 names. A question recorded
`expired` with the cause `attempt-ended` did not stop the attempt, so it
gives no detail. The stop's reason is unchanged.

The loop record that closes the iteration holds the detail in its ending,
as it holds every stop's, and `loop show`'s text prints an ending's detail
after its reason.

### 3.3 The acceptance reason

When the loop stops `operator-required`, `not-accepted`, the stop's detail
is the acceptance in force's word, followed by its reason word where the
acceptance record holds one:

```text
<word>: <reason>
```

for example `not-attempted: attempt-refused`, or `<word>` alone. The reason
word is the one the acceptance record already holds (spec 082 section 3.5);
nothing is added to that record. The acceptance in force is the one
`review show` reports.

The `accept` step's own outcome is unchanged: its `lastRecord` names the
acceptance record, which holds the word and the reason.

### 3.4 The last record of a run step

The outcome of a `run` step names as `lastRecord` the last record about the
run the step started, read after the step as for every other step. The
`run` step is taken only when the spec has no run (spec 083 section 3.4),
so the spec's latest run after the step is the one it started. When the
step left no run, for example a `run` refused before it appended anything,
`lastRecord` is null. The outcome's own `run` stays the intent's, `none`:
an outcome repeats its intent's identity.

### 3.5 What is read

Each detail is read by the loop's world from records that exist: the
question records of spec 080 and the acceptance record of spec 082. No
record kind or member is added, `review show`'s answer is unchanged, and
the driver gains no rule: the world passes a detail beside `next` and
`nextReason`, and the driver puts it on the stop it already makes. Where
the record holds nothing, the stop has no detail.

### 3.6 The question desk's description

`Desk::has_work` described itself as covering a question "answered and not
yet seen delivered", which it does not: once the answer file is written
the desk's clock is closed and that question alone gives it no work. Spec
080 section 3.5 reads `answer-delivered` from the gate's log and sets no
time by which it is recorded; the desk records it at its next pass that
has other work, and at its last pass after the process ends. The
description is corrected to say so. The behavior is unchanged.

### 3.7 The amended spec

Spec 083 section 3.14's `nextReason` table loses `attempt-unresolved`.
Section 3.8's stop detail also holds, for an `operator-required` stop, the
detail of sections 3.2 and 3.3 here. Sections 3.9 and 3.15 are met as
written. No acceptance command of spec 083 is replaced, so this spec
declares no `amends_verification`.

## 4. Out of scope

- Naming an unresolved attempt in `review show`. An attempt whose latest
  reconciliation is `unknown` is, by the record, not supervised; `review
  show` could name it from that record. The loop never reaches it, since
  admission refuses it first, so that is a change to `review show` for an
  operator, not to the loop.
- What `review show` answers while an attempt has no outcome. Unchanged.
- The reason word spec 107 adds for a failed delivery check. Section 3.3
  carries whatever reason word the acceptance record holds, so it applies
  to that word when spec 107 lands, with no change here.

## 5. Resolved decisions

**2026-12-05: withdraw rather than produce.** Producing
`attempt-unresolved` honestly needs a test the record does not hold: either
a probe of the repository lock from `review show`, which a read verb does
not take, or a reading of an `unknown` reconciliation, which the loop never
reaches because admission refuses that attempt first. Either changes
`review show` for no stop the loop can make, so the smaller honest change
is to withdraw the word and leave admission as the one place the state
stops the loop.

**2026-12-05: the detail is the world's, not `review show`'s.** Adding a
detail member to `review show --json` would change spec 082's answer for
every reader. The loop's world already reads the run's records for the
step outcomes and the loop record, so it reads the two details there, and
`review show` is unchanged.

**2026-12-05: implementation.** The driver's `Account` gains `detail`, and
the `operator` row of the step table puts it on the stop it makes. The
loop's world fills it in `account`: for `attempt-not-completed` from
`session::runs` and the question fold, for `not-accepted` from the
`acceptance` member of the `review show` answer it already reads. Before
closing a `run` step the driver reads the spec's latest run and names that
run's last record. `loop show` prints an ending's detail after its reason.
The account's reason set and `Desk::has_work` change only in their
descriptions. The CLI test of section 3.2 appends the question records with
spec 080's own `raise` and `expire` after an `api_error` attempt, since no
recorded stream holds a question open past its expiry.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-loop --locked --test stops stop_detail_
cargo test -p statecraft-loop --locked --test step_table run_step_last_record_
cargo test -p statecraft-cli --locked --test loop_run stop_detail_
cargo test -p statecraft-cli --locked --test loop_run run_step_last_record_
```
