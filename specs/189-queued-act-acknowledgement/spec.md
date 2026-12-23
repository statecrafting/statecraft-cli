---
id: "189-queued-act-acknowledgement"
title: "The host acknowledges a relayed act when its record is durable, not when a verb queued it"
status: draft
implementation: pending
created: "2026-12-23"
summary: >
  Amends specs 121 and 176. run answer, halt and resume exit 0 when they only queue a
  change for the supervisor of a live run, and the worker answers the hub ok
  on exit 0. The supervisor can still refuse the change, and nobody is told.
  The worker now answers ok only when the act's own record exists, refused
  with a word when the record shows it can no longer be taken, and nothing
  while neither is known. Acts it still owes are kept in a file that survives
  a restart. A live attempt also reports that a stop was asked of it.
amends:
  - "121-host-mode-and-hub-login"
  - "176-host-run-stops-on-request"
depends_on:
  - "050-local-halt"
  - "080-work-order-and-questions"
  - "121-host-mode-and-hub-login"
  - "125-desk-aggregate-reads"
  - "126-expected-state-operands"
  - "176-host-run-stops-on-request"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A relayed act is answered ok only when what it asked for is in the run record, or for a host.update applied; an exit 0 whose report says the change was queued is not an answer."
    anchor: "3-1-what-ok-means"
  - id: "R-2"
    kind: requirement
    text: "A queued act is answered ok once a record whose reason ends with the text the worker wrote for that act exists, else refused question-not-open, attempt-ended or stale-halt once the record shows that the act can no longer be taken, each read through record events --json."
    anchor: "3-2-the-fate-of-a-queued-act"
  - id: "R-3"
    kind: requirement
    text: "While neither is known the worker sends no answer for the delivery and looks again at every later heartbeat; no elapsed time makes it answer ok, refused or failed."
    anchor: "3-3-while-neither-is-known"
  - id: "R-4"
    kind: requirement
    text: "An act that may be queued is written to acts-pending, owner-only and durable, before its verb is invoked, and stays there until the hub has taken its answer or the delivery has expired; a delivery named there invokes no verb and is not answered act-replayed, also after a worker restart."
    anchor: "3-4-acts-pending"
  - id: "R-5"
    kind: requirement
    text: "Each entry of the host state's attempts carries stop where run list --json gives that attempt a stop word, and no stop member otherwise."
    anchor: "3-5-a-live-attempt-says-that-a-stop-was-asked"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.7's table gives the result that row names, with the queue taken by the supervisor's own functions."
    anchor: "3-7-scenarios"
    inputs:
      - "crates/statecraft-cli/tests/relay_expect.rs"
      - "crates/statecraft-host/tests/relay.rs"
      - "crates/statecraft-host/tests/worker.rs"
---

# 189: An acknowledgement waits for the record

## 1. Purpose

While a run is live its supervisor holds the repository lock. `run answer`,
`halt` and `resume` then queue the change, say so in their report (`queued`)
and exit 0. The worker reads the exit code and the refusal word, not the
report, and answers the hub `ok`.

The supervisor decides again when it takes the change. It refuses an answer to
a question that was answered or has expired, or whose attempt has ended (spec
080 section 3.5), and records `halt-request-stale` in place of a halt or resume
whose expected head has moved (spec 126 section 3.4). The host has already said
`ok`, and says nothing more. Someone away from the desk believes a stop took
effect when it did not.

Spec 121 section 3.6 defines no answer for a queued act. Spec 050 section 5
(2026-11-01) says that a request is not the halt state, and spec 126 section
3.5 that a caller learns a queued change's fate from the record alone. The
worker is such a caller and does not look.

## 2. Territory

The worker, its relay and its host state in `crates/statecraft-host/`, and the
worker's children in `crates/statecraft-cli/`. No unit is claimed.

## 3. Behavior

### 3.1 What `ok` means

`ok` means that what the act asked for is recorded. For an allow or a deny it
is the answer's record; for a pause, a stop or a resume the halt or resume
entry; for a land or a hold the decision. Those last two, and a ratification,
never queue: a held lock refuses them. A `host.update` keeps its own rule (spec
121 section 3.8).

It does not mean more. After `ok` for a stop the attempt may still be ending
(section 3.5). An answer recorded when no supervisor lives is `ok` and reaches
no session, as today.

In R-4 of spec 121 and in its section 3.6, "answered exactly once" reads: once,
when the fate of the act is known.

### 3.2 The fate of a queued act

An exit 0 whose report has a `queued` member other than `false` is a queued
act. `run answer` writes `true` there, and `halt` and `resume` the name of the
change.

The worker reads the repository's record with `record events --json`, from the
head it noted before it invoked the verb, and takes the first row that holds:

| The record holds | Answer |
|---|---|
| a `question-answer`, `halt` or `resume` record that is this act's | `ok` |
| for a halt or resume, a `halt-request-stale` record that is this act's | `refused stale-halt` |
| for an answer, another answer to that question, or its `expired` record | `refused question-not-open` |
| for an answer, the outcome of the question's attempt | `refused attempt-ended` |
| none of these | nothing (section 3.3) |

1. **Whose record it is.** The worker ends the reason it passes with `relayed
   <act id> from <origin>`, and for a granting act ` assurance <word>` (spec
   121 section 3.6 rules 1 and 4). The records above carry that reason. A
   record is the act's when its reason ends with exactly that text. The end is
   compared and not any part, because a person's note stands before it and
   could quote another act's id.
2. **Why the third and fourth rows are final.** A question takes one answer,
   and only while it is open and its attempt is live. After either record the
   queued answer can only be refused.
3. **The words** exist: the first two are `run answer`'s own refusals and the
   third is `halt`'s. All three fit the acknowledgement's form. No outcome,
   word or wire member is added.
4. A record that cannot be read, or that no longer continues from the head
   noted, decides nothing.

### 3.3 While neither is known

The worker sends no answer. It looks again at each heartbeat, before it builds
the body, so that a fate found there goes out in that heartbeat's `acked`. It
also looks once about a second after it handled an acknowledgement in which an
act was queued: a live supervisor takes its queue four times a second.

There is no `failed` after a time. The request is still queued and may still be
taken, so a word that reads as an end could turn out false.

A look runs one reading verb for each repository with an act owed. It holds up
no other delivery, and a requested stop ends it (spec 176).

### 3.4 `acts-pending`

A file in the host directory beside `acts-answered`, owner-only, written whole
and renamed into place. Per act it holds the act id, the delivery id and its
expiry, the act's kind, the project, the run and question where there are any,
and the head noted. It holds no note and no operator.

1. **Before the verb.** For the five acts that can queue (allow, deny, pause,
   stop, resume) the entry is written after the act id is added to
   `acts-answered` and before the verb is invoked. If it cannot be written,
   nothing is invoked and the act is `failed answered-unrecorded`.
2. **After the verb.** A refusal, or an exit 0 that queued nothing, is the
   answer at once. A queued act stays without one. An answer, once known, is
   written into the entry before it is sent, so that a restart sends the same.
3. **Its end.** The entry is removed when the hub has taken the answer, on the
   acknowledgement route or in a heartbeat it accepted, and otherwise as
   section 6 item 1 says. An act id is never removed from `acts-answered`.
4. **A redelivery.** The hub repeats a delivery until it is answered. One whose
   act id and delivery id are in `acts-pending` runs nothing and is not
   `act-replayed`: it gets the entry's answer, or none yet. The same act under another delivery id is
   `act-replayed`, as today.
5. **A restart.** The new worker reads the file first and goes on looking. That
   covers a worker that died after the verb and before its answer: today the
   redelivery is refused `act-replayed` although the act was applied. If the
   worker died before the verb ran, no record of the act will ever come. The
   verb is still not run, because the two cases look alike; the entry ends as
   rule 3 says.
6. A file that does not read stops the relay of the five kinds, not the
   worker: each is `failed answered-unrecorded` and nothing is invoked.

Spec 176 counts the answers the hub did not take in `unacked` and drops them.
Those of the five kinds are still counted, and are no longer dropped (section
6 item 5). An act with no answer yet is not counted.

### 3.5 A live attempt says that a stop was asked

Spec 121 section 3.5's `attempts` gains `stop`, the word `run list --json`
gives the attempt: `stop-requested` once a halt asked it to stop. Without one
the member is left out.

The other word, `stop-confirmed`, is recorded only after the attempt's
`cancelled` outcome (spec 050 section 3.4), and `attempts` lists live attempts
only. So a reader of the host state sees `stop-requested` and then no attempt
(section 6 item 4).

### 3.6 Together with draft 188

Draft 188 section 3.6, "After queueing", describes the fault corrected here,
and its section 4 leaves it out of scope. If this spec is ratified, `ok` no
longer comes when an answer is queued, whichever is ratified first. The two
change different steps: 188 what a verb is given, this spec what its answer
means.

One case is slower. Under 188 a supervisor may refuse a queued allow with
`stale-attempt`, `stale-question` or `stale-input`. That adds no record of its
own and the question stays open, so the worker keeps looking and answers
`question-not-open` when the question closes. The first comparison read the
same unchanging record, so this needs a damaged request to happen.

### 3.7 Scenarios

| Case | Required result |
|---|---|
| Allow while a run is live; the supervisor records it | No answer until then; then `ok` |
| Allow queued; a desk's deny is recorded first | `refused question-not-open`; never `ok` |
| Allow queued; the question expires | `refused question-not-open` |
| Allow queued; the attempt's outcome is recorded and its question has no end | `refused attempt-ended` |
| Stop queued; another change moved the head | `refused stale-halt`; never `ok` |
| Stop queued and recorded | `ok`; the attempt reports `stop-requested` while it lives |
| A second act's note quotes the first act's `relayed <id> from <origin>` | Neither is taken for the other |
| Queued, and the supervisor takes nothing for an hour | No answer; no `failed` |
| Queued; the hub delivers it again | No verb runs; no answer; not `act-replayed` |
| Queued; the worker is killed and started; the record then appears | `ok` once |
| Killed after the verb recorded the act and before its answer | `ok` after the restart |
| Known, and the hub unreachable at that moment | The same answer again later, also after a restart |
| No run live; the verb records at once | `ok` at once, as today |
| The verb refuses at once | `refused` with its word, as today |

## 4. Out of scope

What a reader shows between a delivery and its answer. The verbs, their exit
codes and what a desk sees: `queued` with exit 0 is right for a person who can
read the record. New inbox item kinds (spec 129 is unchanged). Refusing an
answer that reaches no session. Land, hold and ratify after a worker dies
between the verb and the answer, which stay `act-replayed`.

## 5. Resolved decisions

None. An agent wrote this draft, and every answer in section 3 is that agent's
choice, not the owner's. The drafted answers settle nothing until the owner
ratifies.

## 6. Open for the owner

1. **A delivery expires while its act is still owed.** The hub stops repeating
   an expired delivery, and an answer that comes later may not be kept.
   - *(a) One last look after the expiry; what is known is sent; then the entry
     is dropped without an answer.*
   - *(b) Keep looking until the fate is known, however long.*
   - *(c) Answer `refused` or `failed` at the expiry.*

   Recommendation: (a). (c) can be false, since the request is still queued.
   (b) can last for good and tells nobody.
   Consequence: the sender sees a delivery that was never answered and must
   show that as not confirmed. It is common for a question that nobody
   answers in time, if its delivery ends when the question does; the inbox item
   closes as `expired` all the same (spec 129). A stop may take effect after
   that, and shows in the host state's `halt`.
2. **A request that no supervisor takes.** A run can end just after the act was
   queued. The next `halt`, `resume`, `run` or `run reconcile` then takes a
   halt, and the next `run answer` an answer.
   - *(a) Leave it, and the act stays owed.*
   - *(b) The worker invokes something that takes the queue once the lock is
     free.* No verb does only that; one would be new.

   Recommendation: (a). `run` takes the queue before it admits anything, so
   nothing starts past a queued pause. An answer without its attempt is of no
   use. Consequence: such a pause holds, and still reads as not confirmed until
   the next verb or the expiry.
3. **How soon does the worker look?**
   - *(a) At each heartbeat, and once about a second after the act.*
   - *(b) At each heartbeat only.*

   Recommendation: (a). At the default period (b) would make nearly every
   allow take 15 seconds to confirm. Consequence of (a): one more read, and up
   to a second more in a cycle that queued an act.
4. **Does the host state ever say `stop-confirmed`?**
   - *(a) No; an attempt that ended leaves the list.*
   - *(b) Yes; an attempt a halt stopped stays listed while that halt stands.*

   Recommendation: (a), because `attempts` stays a list of live attempts, which
   spec 121's update refusal `runs-live` counts. Consequence: a reader learns
   that the attempt is over, not whether it was cancelled or finished first.
5. **Is an answer the hub did not take kept across a stop?** Spec 176 section 6
   item 3, closed by the owner on 2026-12-22, drops it.
   - *(a) Keep it for the five kinds, in `acts-pending`.*
   - *(b) Leave 176 as decided: a stop drops the answers already known and keeps
     only the acts with no answer yet.*

   Recommendation: (a). The file exists for the owed acts anyway, and under (b)
   the redelivery of an applied act is refused `act-replayed`, which is false.
   Consequence: it changes a decision of the owner's for these kinds, and spec
   176's sections 3.2 and 6 read so.

## Verification

```verify:cli
cargo test -p statecraft-cli --locked --test relay_expect queued_
cargo test -p statecraft-host --locked --test relay queued_
cargo test -p statecraft-host --locked --test worker queued_
```
