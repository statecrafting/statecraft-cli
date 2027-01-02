---
id: "225-a-timer-may-send-a-runs-records"
title: "A timer that a person set up may start the submission of a delegated run's change and records, and the run itself never does"
status: approved
implementation: in-progress
created: "2027-01-02"
summary: >
  Amends spec 123 section 3.1 and spec 154 section 3.7, which leave every
  submission of a run's records to a person. For a delegated run, a timer that
  the person set up may start `hosted submit-records` too. No run, loop, hook or
  host worker does. What may be sent, under which chain and in which order
  stays as it is.
amends:
  - "123-run-record-submission"
  - "154-delegated-run-lifecycle"
extends:
  # `hosted submit-records --delegated` and its tests.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "123-run-record-submission"
  - "154-delegated-run-lifecycle"
obligations:
  - id: "R-1"
    kind: requirement
    text: "For a delegated run, `hosted submit-records` is started by a person or by a timer that person set up; no other verb, no step of a run, a loop or a review, no hook and no host-mode worker starts it, and the product sets up no timer; for a chainless run, and for `hosted submit`, only the person starts it, as before."
    anchor: "3-1-who-may-start-it"
  - id: "R-2"
    kind: requirement
    text: "Started again where the local ledger of spec 123 section 3.7 holds every record that may be sent as accepted by that cell, the verb makes no request; a group whose answer was lost is sent again with the same key and the same bytes; and without a terminal the verb asks nothing and ends with the word it has."
    anchor: "3-2-started-again-and-again"
---

# 225: A timer may send a run's records

## 1. Purpose

A machine can decide a review only after the change is registered and its records are at the cell
(spec 224). Spec 123 has one verb for both, `hosted submit-records`, which registers each revision
before it sends what belongs to it. It sends "only on the operator's explicit invocation", and spec
154 section 3.7 says the same of a delegated run. Then no review reaches the machine without a
person. The owner decided on 2027-01-02 that a timer the person set up may start it too.

## 2. Territory

The implementing change edits `crates/statecraft-cli/` and declares its `extends` edge there. This
text declares none.

## 3. Behavior

### 3.1 Who may start it

This is added to rule 4 of spec 123 section 3.1, and to the sentence of spec 154 section 3.7 that
begins "They stay the operator's explicit verbs":

> For a delegated run, a timer that the person set up may start `hosted submit-records` too. No
> other verb, no step of a run, a loop or a review, no hook and no host-mode worker starts it.

The product sets up no timer and offers none. A timer is the person's own, on their own computer.
Started by one, the verb sends the records of delegated runs alone: it is given `--delegated`, which
leaves every chainless run out.

`hosted submit` of spec 038 stays the person's, and a timer has no need of it.

Everything else of those sections stays: what is sent and what is withheld, under which attempt's
chain, in which order, and every check before a request.

### 3.2 Started again and again

A timer starts the verb whether or not there is something to send.

- What was sent stands in the local ledger of spec 123 section 3.7, in the product home. Where that
  holds every record that may be sent as accepted by this cell, the verb makes no request and ends 0.
- Where an answer was lost, the ledger holds nothing of that group. It is sent again with the same
  key and the same bytes, and the cell answers it as the repeat it is (spec 123 section 3.6).
- A group the cell refused is answered with the same refusal at each start, until a person acts.
- It asks nothing at a terminal it does not have. What needs a person ends with its word, as
  `delegation-host-unbound` does today.
- Judges' records exist only after the judges have run. What was not there at one start is sent at
  the next, while the attempt's chain can still be used.

**The time there is.** A change is registered under its own attempt's chain, before the grant ends
and before a later attempt of the same run starts (spec 154 section 3.7). What no start has sent by
then cannot be sent as delegated, and no machine can decide it.

## 4. Out of scope

- The sending of a chainless run's records, which stays the person's.
- Which records may be sent.

## 5. Resolved decisions

**2027-01-02 (owner): a timer, and not the run.** If the run sent its own records, whatever controls
the run would also control when it is judged. Cost: records leave the computer without somebody
looking at each.

**2027-01-02 (drafting): one verb, and delegated runs alone.** That verb does all a machine's
decision needs. Cost: a person who wants a timer for other runs does not have it from this spec.

**2027-01-02 (implementation): each run by itself.** `--delegated` sends every delegated run of the
declared cell, oldest first, each as `--run` sends it; the two options exclude each other. A refusal
stands until a person acts, so it ends its own run's sending and not the next one's, or one run
would keep every later change from a machine. A failed request ends the invocation, as in spec 123
section 3.6 rule 5. The exit is the highest of the runs' own. A run that was started at another cell
is named and left out, since nothing of it may be sent here. Cost: a run that is refused for good
keeps the exit at 2 at every start, and only the answer says which run it is.

## 6. Open for the owner

Nothing.

## Verification

The test is written by the implementing change.

```verify:cli
cargo test -p statecraft-cli --locked --test hosted_submit_records started_again_
```
