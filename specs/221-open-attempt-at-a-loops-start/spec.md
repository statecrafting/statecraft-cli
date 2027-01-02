---
id: "221-open-attempt-at-a-loops-start"
title: "A loop that starts while an attempt has no outcome is refused with live-attempt, also where that attempt's delegation is revoked"
status: approved
implementation: complete
created: "2027-01-02"
summary: >
  Corrects one row of spec 217's scenarios. For a run whose delegation is
  revoked and that has an attempt with no outcome, the row names
  `other-run-open` in every case. Spec 083 refuses a loop `live-attempt` before
  it looks for a spec to build, so that is the answer where the attempt is there
  when the loop starts. `other-run-open` is the answer where the attempt comes up
  while the loop runs. No code and no protection changes.
amends:
  - "217-renewal-and-revocation"
depends_on:
  - "083-loop-driver"
  - "217-renewal-and-revocation"
obligations:
  - id: "R-1"
    kind: requirement
    text: "For a run whose delegation has `delegation-revoked` on this host's record and that has an attempt with no outcome, `loop run` is `refused`, `live-attempt`, where the attempt is on the record when the loop starts, and stops `operator-required`, `other-run-open`, where its look for another run of the spec meets the attempt later."
    anchor: "3-behavior"
  - id: "V-1"
    kind: verification
    text: "Against a scripted cell, a loop that starts while such an attempt is on the record is refused `live-attempt` and starts nothing, and the look for another run does not count that run as ended until a person has settled the attempt."
    anchor: "3-behavior"
    inputs:
      - "crates/statecraft-cli/src/attempt_chain.rs"
      - "crates/statecraft-cli/src/loop_run.rs"
      - "crates/statecraft-cli/tests/delegated_run.rs"
---

# 221: An open attempt when a loop starts

## 1. Purpose

Spec 217 section 3.4 has this row: the word `delegation-revoked` is on record, and an
attempt of the run has no outcome; the result is `operator-required`, `other-run-open`.

`loop run` gives another answer where that attempt is there when it starts. Spec 083
has it check first that no attempt is live, and it refuses `live-attempt`, naming the
attempt, before it looks for a spec to build. The row named a result that a person who
starts a loop in that state never sees.

## 2. Territory

None of its own. It changes no code.

## 3. Behavior

In place of that row of spec 217 section 3.4:

| The case | The result |
|---|---|
| The word is on record, and an attempt of the run has no outcome when the loop starts | `refused`, `live-attempt`, naming the attempt (spec 083) |
| The word is on record, and the loop's look for another run meets an attempt with no outcome that came up after the loop started | `operator-required`, `other-run-open` |

Both start nothing. The first is the stricter one: the loop ends before it looks at any
spec. In both a person settles the attempt with `run reconcile`, or waits for its
outcome, and starts the loop again.

Everything else of spec 217 stays: the two conditions under which a run counts as ended,
the word each verb keeps, and every other row.

## 4. Out of scope

- The check for a live attempt itself, which is spec 083's and spec 003's.

## 5. Resolved decisions

None.

## 6. Open for the owner

Nothing.

## Verification

The test comes with the change that implements spec 217.

```verify:cli
cargo test -p statecraft-cli --locked --test delegated_run revoked_run_with_an_attempt_that_has_no_outcome_is_open
```
