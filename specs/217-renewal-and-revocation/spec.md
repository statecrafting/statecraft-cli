---
id: "217-renewal-and-revocation"
title: "A renewal the cell answers rate-limited is asked for again, and a run whose delegation is revoked no longer holds up a loop"
status: approved
implementation: in-progress
created: "2027-01-01"
summary: >
  Amends spec 154 in two places. Its supervisor asks for no further renewal once
  the cell has answered one `rate-limited`, so an attempt that is doing well ends
  with its lease although the bound lifts within the hour. It now asks again, at
  most once a minute, until the lease ends. And its loop stops at any other run of
  the spec that has not ended, except one whose Root has ended, so a run under a
  revoked delegation holds up a loop under a new one for up to a week. Such a run
  now counts as ended, once this host has the cell's word and no attempt of the
  run is alive.
amends:
  - "154-delegated-run-lifecycle"
extends:
  # The lease's schedule, the kept word, and the loop's look for another run.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "003-work-and-run-semantics"
  - "083-loop-driver"
  - "154-delegated-run-lifecycle"
obligations:
  - id: "R-1"
    kind: requirement
    text: "While a delegated attempt runs, a renewal that the cell answers `rate-limited` is asked for again as one it did not answer is, at most once a minute, until the cell signs a block, gives another word, or the lease ends; at the lease's end the attempt is ended `interrupted` with the last word as the reason."
    anchor: "3-1-a-rate-limited-renewal"
  - id: "R-2"
    kind: requirement
    text: "Every verb that receives `delegation-revoked` for a delegation, at a mint, a renewal, a registration or a submission, leaves that word on this host's record for that delegation before it returns, and reports the failure where it cannot."
    anchor: "3-2-a-revoked-delegation"
  - id: "R-3"
    kind: requirement
    text: "Where `loop run` looks for another run of a spec that has not ended, it passes over a run whose delegation has `delegation-revoked` on this host's record and none of whose attempts is without an outcome, as it does over one whose Root has ended; with either condition missing, or a record that does not read, it does not pass over the run."
    anchor: "3-2-a-revoked-delegation"
  - id: "I-1"
    kind: invariant
    text: "No attempt of a spec is started while another attempt of it is alive on this host; the cell's lease between hosts, the stop of a loop under the revoked delegation itself, a mint answered `rate-limited`, and a renewal that a submitting verb asks for are as spec 154 has them."
    anchor: "3-3-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.4's table gives the result that row names, against a scripted cell."
    anchor: "3-4-scenarios"
    inputs:
      - "crates/statecraft-cli/src/lease.rs"
      - "crates/statecraft-cli/src/attempt_chain.rs"
      - "crates/statecraft-cli/src/loop_run.rs"
      - "crates/statecraft-cli/tests/delegated_run.rs"
---

# 217: A limited renewal is asked again, and a revoked run is over

## 1. Purpose

Two rules of spec 154 cost more than they protect.

**A renewal answered `rate-limited`.** Spec 154 section 3.10 rule 3 asks again only for
a renewal the cell did not answer. Every other refusal ends the asking. The cell bounds
the blocks it signs for one host in an hour, and a renewal is one of them. A host that
meets the bound at half the lease therefore never asks again, and its attempt is
interrupted at the lease's end, although the bound has lifted long before.

**A revoked delegation.** By spec 154 section 5 item 9 a loop stops
`operator-required`, `other-run-open`, where another run of the spec has not ended,
unless that run's Root has ended. A revocation is no such end. A person who revokes a
delegation and grants a new one finds the loop stopped by the old run until the old
Root's own end, a week at most, though no attempt of that run can ever be minted again.

## 2. Territory

This spec establishes no file. The implementing change edits the lease, the kept words
of a delegation and the loop in `crates/statecraft-cli/`, with their tests, and declares
its `extends` edges there. This text declares none.

## 3. Behavior

### 3.1 A rate-limited renewal

The supervisor of a running attempt treats `rate-limited` on a renewal as it treats no
answer: it asks again, at most once a minute, until one of these:

| What happens | The attempt |
|---|---|
| The cell signs a block | goes on under it |
| The cell gives another word | that word's rule in spec 154 holds |
| The lease ends | ends `interrupted`, with the last word as the reason |

The cell counts the blocks it signs, so a refused request brings a host no nearer to
the bound. Once a minute for what is left of the lease is at most 120 requests, since a
lease is four hours at most and the first is asked at its half.

### 3.2 A revoked delegation

**The word is kept.** `delegation-revoked` is final: the cell gives it for a revoked
delegation and for one whose person was suspended, revoked or changed generation, and
only a new grant gives a new delegation. So any verb that receives it, whatever it had
asked for, keeps it on this host for that delegation. One that cannot write it says so
beside its own result, and the run does not count as ended. A word that reached this host in no
answer is unknown to it. A revocation made on a phone is therefore seen at the next
request under that delegation, not before.

**A run then counts as ended** for spec 154 section 5 item 9 when both hold:

1. the word is on this host's record for the run's delegation; and
2. no attempt of the run is alive: each has an outcome on the record.

The second is needed because an attempt may run on after a revocation until its next
refused request. An attempt with no outcome counts as alive, also where its supervisor
is gone. A person settles such a one with `run reconcile`, as today.

**A pull request that is still open.** The loop never opens a second one beside it: it
carries a delivered run to its end before it looks for a spec to build (spec 083 section
3.4), and stops there until a person merges or closes that pull request. A person who
starts a new run by hand can come to two open pull requests for one spec, as today, and
closes the one they do not want.

The rule holds for every loop that meets the run: one under another delegation, and one
under none.

### 3.3 What does not change

- A loop under the revoked delegation itself stops `operator-required`,
  `delegation-revoked` (spec 154 section 3.12 item 3).
- A mint answered `rate-limited` is refused with that word, and the loop stops `waiting`.
- A renewal that a submitting verb asks for is asked once. A person can run the verb
  again.
- One attempt is alive per repository (spec 003), whichever run it is of.
- An attempt on another host is the cell's to hold off, by its lease.
- The run that counts as ended keeps its record, and what is left of it is submitted by
  the person's own sign-in (spec 154 section 3.7).

### 3.4 Scenarios

| The case | The result |
|---|---|
| A renewal is answered `rate-limited`, and the one a minute later with a block | the attempt goes on and completes |
| Every renewal is answered `rate-limited` | no two are less than a minute apart; the attempt ends `interrupted` at the lease's end, `rate-limited` |
| A renewal is answered `rate-limited`, then `delegation-revoked` | the attempt ends at once, `delegation-revoked` |
| A run whose attempt ended `delegation-revoked`, and a loop under a new delegation | the loop starts a run of its own |
| The same, and a loop under no delegation | the loop starts a run |
| The word came at the mint of a later attempt, or while records were submitted | as the two rows above |
| The word is on record, and the run's pull request is still open | the loop carries that run first, `operator-required`, `land-arm-delegated` where it could be armed |
| The word cannot be written | the verb reports it; a later loop stops `operator-required`, `other-run-open` |
| The word is on record, and an attempt of the run has no outcome | `operator-required`, `other-run-open` |
| The delegation was revoked, and this host has had no such answer | `operator-required`, `other-run-open` |
| The kept words do not read | no run is started |

## 4. Out of scope

- Asking the cell whether a delegation still holds. No such route exists.
- The cell's bounds and its lease between hosts.
- Ending a run by hand.

## 5. Resolved decisions

**2027-01-01 (owner's decision of that date, "all decisions as recommended (A)").** The
two rules are the owner's answers to two questions that the build of spec 154 raised. The
answers do not ratify this text.

| Question | Answer | Why, and what it costs |
|---|---|---|
| A renewal is rate-limited | ask again at most once a minute until the lease ends | the bound lifts within the hour and work in progress is kept; the cell gets up to 120 more requests from that host |
| A delegation is revoked while its run is open | the revocation counts as the run's end | nothing can be minted under it again; work that run had not delivered is no longer waited for |

The two conditions of section 3.2 are this text's own. They keep what item 9 of spec 154
is for: two attempts of one spec are never alive at once.

**2027-01-02 (implementation): a renewal's answer keeps the word itself.** The thread
that asks for the renewal writes `delegation-revoked` before it hands the answer on, so
the word is kept also where the attempt ended while the cell answered. One line for a
delegation is the rule. Two requests answered at the same moment may each write it, and a
second line changes nothing. The cost is that such a write may come after the attempt's
outcome is recorded.

## 6. Open for the owner

Nothing.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-cli --locked --lib lease
cargo test -p statecraft-cli --locked --test delegated_run rate_limited_
cargo test -p statecraft-cli --locked --test delegated_run revoked_
```
