---
id: "126-expected-state-operands"
title: "review land, review hold, halt and resume take the state their caller saw, and refuse stale when the record has moved"
status: approved
implementation: complete
created: "2026-12-05"
summary: >
  Amends specs 003, 050 and 082. Today an operator's decision replaces any
  decision in force, and a resume lifts whatever halt stands, so an act made
  on one surface after a different act on another silently overwrites it.
  This spec adds optional expected-state operands: the attempt, the
  acceptance record and the decision in force on review land and review
  hold, and the halt head on halt and resume. Each operand is compared
  under the repository lock, in the same hold as the append; a mismatch is
  refused with exit 2, error kind stale and a reason word naming what moved,
  and the answer carries the state now in force. Without the operands every
  verb behaves exactly as today. run answer needs nothing: spec 080's
  question-not-open already refuses a second answer in the same hold. The
  halt state read gains the head a caller passes. Platform draft 010 (its
  missing surface M-6) and cli draft 121 are the callers.
amends:
  - "003-work-and-run-semantics"
  - "050-local-halt"
  - "082-judges-and-decision"
extends:
  # The halt head in the halt fold, the queued request's expectation, its
  # applier's recheck and the halt-request-stale evidence record.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The operands of review land, review hold, halt and resume, their stale
  # refusals, and the head and stale requests in the halt answers and run list.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "048-run-operations"
  - "050-local-halt"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
  - "083-loop-driver"
obligations:
  - id: "R-1"
    kind: requirement
    text: "review land and review hold accept --expect-attempt <n>, --expect-acceptance <record-digest|none> and --expect-decision <record-digest|none>; each operand given is compared, after the repository lock is taken and the run folded and before anything is appended, with the latest attempt's number, the digest of the acceptance in force and the digest of the decision in force as review show computes them; a mismatch refuses with exit 2, error kind stale and reason stale-attempt, stale-acceptance or stale-decision, appends nothing, and names the expected and the current value."
    anchor: "3-2-the-decision-verbs"
  - id: "R-2"
    kind: requirement
    text: "The expectation checks of review land and review hold run before every other refusal of spec 082 section 3.6 and spec 087, in the order attempt, acceptance, decision, and a stale-decision answer carries the decision record in force: its id, digest, value and who decided it."
    anchor: "3-2-the-decision-verbs"
  - id: "R-3"
    kind: requirement
    text: "halt and resume accept --expect-halt <record-hash|none>, compared with the halt head (the record hash of the latest halt or resume entry, none when the record holds neither) after queued requests are applied and the halt state folded under the lock, before the entry is appended; a mismatch refuses with exit 2, error kind stale and reason stale-halt, appends nothing, and carries the current head and halt state."
    anchor: "3-3-the-halt-verbs"
  - id: "R-4"
    kind: requirement
    text: "When halt or resume with --expect-halt finds the lock held, it compares against the record as read without the lock and refuses stale-halt on a mismatch, queuing nothing; on a match it queues a request carrying the expectation, and whichever writer applies the request compares it again under its own lock, after the replay guard of spec 050, and on a mismatch appends a halt-request-stale evidence record naming the request instead of the entry, then removes the request."
    anchor: "3-4-a-queued-change"
  - id: "R-5"
    kind: requirement
    text: "The halt member of run list --json and the state member of the halt and resume answers carry head; the halt member of run list --json carries staleRequests, every halt-request-stale record oldest first; a queued answer carries the request's name and the expectation it carries; an answer that applied queued requests reports those refused stale beside those applied."
    anchor: "3-5-what-a-caller-reads"
  - id: "I-1"
    kind: invariant
    text: "A verb invoked without an expectation operand appends the same records, writes the same request bytes and gives the same answer as before this spec, except for the new members of section 3.5."
    anchor: "3-6-without-the-operands"
  - id: "I-2"
    kind: invariant
    text: "The halt-request-stale record is of kind evidence and is read by no fold that admits, halts or decides anything; the halt fold of spec 050 reads exactly the records it read before."
    anchor: "3-4-a-queued-change"
  - id: "V-1"
    kind: verification
    text: "Against fixture homes: a hold recorded after a caller read none refuses that caller's land --expect-decision none with stale-decision naming the hold and its operator, and appends nothing; a matching expectation records as today; a rework attempt refuses --expect-attempt of the earlier one; a resume whose --expect-halt names a head that a later halt replaced refuses stale-halt; a queued resume whose expectation no longer holds when the supervisor applies it appends a halt-request-stale record and no resume entry, and run list --json lists it; each verb without the operands is unchanged."
    anchor: "3-7-observable-negative-cases"
    inputs:
      - "crates/statecraft-cli/src/decision.rs"
      - "crates/statecraft-run/src/halt.rs"
---

# 126: Expected-state operands on the decision and halt verbs

## 1. Purpose

Two surfaces will soon act on one record. A person at the desk runs
`review hold`; the same person, or another operator, taps Land on the phone
from a card loaded a minute earlier. Spec 082 section 3.6 says "an operator
may replace any decision", so the land is recorded over the hold and nothing
says the phone's operator never saw the hold. The halt verbs have the same
gap: a `resume` from a card that showed one halt lifts a halt somebody set
after the card was drawn.

Platform draft 010 (the phone surface) names this as missing surface M-6 in
its section 3.7: "the decision in force on `review land` and `review hold`,
the halt state on `halt` and `resume`, each refused `stale` on mismatch".
Its section 3.5 (B-7) binds every phone act to the state the person was
shown, and has the host refuse an act whose binding differs from the record
when it applies it. Cli draft 121 (host mode) section 3.6 is the host half:
its worker invokes these verbs for a relayed act and passes the verb's
refusal back. Neither can keep B-7 unless the verb can compare.

This spec is that comparison: optional operands that state what the caller
saw, compared under the lock in the hold that appends, refused with a word
the caller can branch on. A caller that passes nothing gets today's verbs.

## 2. Territory

No file is claimed, as spec 102 section 2 has a draft do. The decision verbs
are `crates/statecraft-cli/src/decision.rs` and their parsing in
`crates/statecraft-cli/src/main.rs` (spec 082's verbs, spec 006's crate);
the decision in force is `crates/statecraft-run/src/review.rs` (spec 003's
crate, as spec 082 extends it); the halt verbs, the halt fold and the queue
are `crates/statecraft-cli/src/main.rs`, `crates/statecraft-cli/src/slice.rs`
and `crates/statecraft-run/src/halt.rs` (spec 050). The implementing change
declares the `extends` edges.

## 3. Behavior

### 3.1 Names and values

| Operand | On | Compared with | Read from |
|---|---|---|---|
| `--expect-attempt <n>` | `review land`, `review hold` | the run's latest attempt number | `review show --json` `attempt` |
| `--expect-acceptance <record-digest\|none>` | `review land`, `review hold` | the digest of the acceptance record in force for that attempt; `none` when the attempt has none | `review show --json` `acceptance.digest`, or `none` where it reads `not-recorded` |
| `--expect-decision <record-digest\|none>` | `review land`, `review hold` | the digest of the decision in force; `none` when the run is undecided | `review show --json` `decision.digest`, or `none` where it is `null` |
| `--expect-halt <record-hash\|none>` | `halt`, `resume` | the halt head of section 3.3 | `run list --json` `halt.head` (section 3.5), or `none` where it is `null` |

Each operand is a flag, spelled `--name <value>` or `--name=<value>`, as
`--scope` and `--finding` are, and may appear anywhere after the path. Each
is given at most once; a second occurrence or a missing value is usage
(exit 3). A value is compared as an exact string, and `none` is the one
reserved word. A record digest is the `digest` member spec 082 section 3.5
already reports for every review record, the SHA-256 of the payload as
stored; a record hash is the run record's own link hash (spec 003 section
3.3).

### 3.2 The decision verbs

`review land` and `review hold` take the lock and fold the run as today
(spec 082 section 3.1). Then, before any other refusal of spec 082 section
3.6 or spec 087 section 3.3 (`operator-and-reason-required`, `delivered`,
`not-accepted`, `candidate-moved`, `unknown-finding`), each operand given is
compared, in this order:

1. `--expect-attempt` with the latest attempt's number: mismatch is
   `stale-attempt`.
2. `--expect-acceptance` with the acceptance record in force for that
   attempt: mismatch is `stale-acceptance`.
3. `--expect-decision` with the decision in force: mismatch is
   `stale-decision`.

The decision in force is the one `review show` reports. `review show`
already reads a decision as not in force when the candidate branch has left
the acceptance's candidate (its `stale` acceptance); the comparison uses
that same reading, so a caller that read `decision: null` and passes `none`
is never refused naming a decision `review show` did not display.

A refusal exits 2 with error kind `stale` (spec 006 section 3.4's
vocabulary), appends nothing and answers:

```json
{ "outcome": "refused", "reason": "stale-decision",
  "expected": "<as given>", "current": "<digest or none>",
  "decision": { "id": "decision-000007", "digest": "...", "value": "hold", "by": "..." },
  "detail": "..." }
```

`decision` is the record in force as `review show` renders it (absent when
none is); a `stale-acceptance` answer carries `acceptance` the same way, and
a `stale-attempt` answer the current `attempt`. The human rendering names
the winning record and who made it, which is what platform draft 010 B-7
asks the refusal to name.

A match changes nothing: the verb continues to its own checks and records
exactly what it records today. The new decision's digest is already in the
verb's `--json` answer (`decision.digest`), so a caller holds the value to
pass next without another read.

### 3.3 The halt verbs

The **halt head** of a repository is the record hash of the latest `halt`
or `resume` entry in its run record (spec 050 section 3.1), and `none` when
the record holds neither. A `stop-confirmed` entry does not move it, and
neither does any record of another kind.

`halt` and `resume` holding the lock apply queued requests first, as today
(spec 050 section 5, 2026-11-01), fold the halt state, and then compare
`--expect-halt` with the head. A mismatch exits 2, error kind `stale`,
reason `stale-halt`, appends nothing, and answers with `expected`,
`current` and `state` (the folded halt state with its head). An unreadable
halt state refuses `halt-state-unreadable` before any comparison, as today.
A match continues to the append unchanged.

Requests applied before the comparison are part of the state compared
against: a request queued by someone else is a change the caller did not
see.

### 3.4 A queued change

While a `run` holds the lock, `halt` and `resume` queue a request for its
supervisor (spec 050 section 5, 2026-11-01). With `--expect-halt`:

1. The verb opens the record without the lock, as `run list` does, folds
   the halt state and compares. A mismatch refuses `stale-halt` and queues
   nothing; this answers most stale acts at once.
2. A match queues the request with one more member, `expectHalt`, holding
   the value given. The answer is `queued`, as today, and also names the
   request (section 3.5).
3. The writer that applies the request, the supervisor at its poll or the
   next `halt`, `resume`, `run` or `run reconcile`, compares again under
   its own lock, after spec 050's replay guard (a request whose entry is
   already the record's last halt or resume is removed, not compared) and
   after the requests queued before it.
4. On a match it appends the entry, as today. On a mismatch it appends,
   instead of the entry, a record of kind `evidence`, subject
   `halt-request-stale`, holding the request's file name, its change,
   scopes, operator, reason and time, the expected and the current head;
   then it removes the request, once that record is durable. The attempt is
   not stopped and nothing else changes.

The comparison of step 3 is the one that binds; step 1 is an early answer
against a state that can still move. A request without `expectHalt` is
applied exactly as today.

### 3.5 What a caller reads

What a caller needs to pass, and where it reads it:

| Value | Exists today | Added here |
|---|---|---|
| Latest attempt, acceptance digest, decision digest | `review show --json`: `attempt`, `acceptance` (a record with `digest`, or `not-recorded`), `decision` (a record with `digest`, or `null`) (spec 082 section 3.11) | nothing |
| The decision just recorded | `review land --json`, `review hold --json`: `decision`, with `digest` | nothing |
| Halt head | not exposed: `run list --json` `halt` carries `halted` and `unreadable` only; the `halt` and `resume` answers' `state` carries `halted` and `stops` | `head` in both (the record hash, or `null`) |
| A queued change's fate | not exposed: the queued answer names the request's path, and a request is not the halt state | `staleRequests` in `run list --json` `halt`, each with the request's file name; the queued answer's `expectHalt` |
| Requests applied by this call | `appliedFromQueue` in the `halt` and `resume` answers | `staleFromQueue` beside it |

A caller that queued a change knows its outcome from the record alone: the
request file is gone and `staleRequests` names it (refused), or the file is
gone and no stale record names it (applied, in the order queued). JSON
output is a contract to which adding a member is compatible (spec 006
section 3.4); no member is removed or retyped.

### 3.6 Without the operands

A verb invoked with none of these operands takes exactly today's path: the
same checks in the same order, the same records, the same request bytes (no
`expectHalt` member is written), and the same answers apart from the
members section 3.5 adds. The loop driver of spec 083 invokes none of these
four verbs (its section 3.11: it never records `review land` or `review
hold` and never lifts a halt), so it is unaffected.

### 3.7 Observable negative cases

| Case | Required behavior |
|---|---|
| Caller reads `decision: null`; another operator records `review hold`; caller runs `review land ... --expect-decision none` | Exit 2, `stale-decision`, naming the hold's id and operator; nothing appended. |
| The same with `--expect-decision <digest of that hold>` | Recorded `land`, as today. |
| `review hold --expect-attempt 2` after `run --rework` started attempt 3 | Exit 2, `stale-attempt`, current 3. |
| `review land --expect-acceptance <old>` after `accept` formed a new acceptance | Exit 2, `stale-acceptance`; not `not-accepted`, whatever the new one reads. |
| `review land --expect-decision none` on a delivered run whose decision in force is the caller's expectation | Exit 2, `delivered`, as today: the expectation held. |
| `resume --expect-halt <h1>` after a second `halt` moved the head to `h2` | Exit 2, `stale-halt`, current `h2`, the halt state in the answer. |
| `resume --expect-halt <h1>` after only a `stop-confirmed` was appended | Recorded, as today. |
| `halt --expect-halt none` while a `run` holds the lock and nothing was ever halted | Queued with `expectHalt: none`; the supervisor appends the halt at its poll. |
| A queued `resume` with `expectHalt: h1`, applied after another queued `halt` moved the head | No resume entry; a `halt-request-stale` record; the request removed; `run list --json` lists it. |
| `review land --expect-decision` with no value, or given twice | Exit 3, usage. |
| Any of the four verbs without the operands | Unchanged. |

### 3.8 The amended specs

- **Spec 082 section 3.1**: `review land` and `review hold` gain the three
  operands. **Section 3.6**: "an operator may replace any decision" holds
  only where no `--expect-decision` is given or the one given is the
  decision in force. **Section 3.11**: `stale-attempt`, `stale-acceptance`
  and `stale-decision` join the 2 column of both verbs.
- **Spec 050 section 3.5 and section 5 (2026-11-01)**: `halt` and `resume`
  gain `--expect-halt`; a queued request may carry `expectHalt`, and its
  applier may record `halt-request-stale` in place of the entry it asked
  for. Its closed refusal set gains `stale-halt` beside `halted` and
  `halt-state-unreadable`. The `runs` rendering gains the head.
- **Spec 003 section 3.3**: one more evidence subject, `halt-request-stale`,
  read by no fold that decides anything (I-2).

No acceptance command of the amended specs is replaced, so this spec
declares no `amends_verification`.

## 4. Out of scope

- **`run answer`.** A question is `open` and then exactly one of `allowed`,
  `denied` or `expired` (spec 080 section 3.4), and the supervisor's
  `record_answer` refuses an answer to a question that is not `open`
  (`question-not-open`) in the same hold as its append. The question id is
  the binding; a second answer can never replace the first. A caller whose
  queued answer lost learns it from the answer record `run events` returns.
  Spec 080 is not amended.
- **`review decide`, `land open`, `land record`, `run --rework`.** The loop
  driver invokes them from a read it made a moment before in one process;
  no phone or relayed act reaches them (platform draft 010 section 3.2, cli
  draft 121 section 3.6). An operand for them is a later change if one is
  needed.
- **Binding the verdicts.** A verdict that arrives after the caller read the
  account changes neither the acceptance nor the decision in force; see
  section 5, 2026-12-09.
- **A per-scope halt binding**: see section 5, 2026-12-09.
- **Whether a relayed act must carry the operands.** That is the caller's
  rule (cli draft 121); see section 5, 2026-12-09.
- **Signatures, the hub, the phone and relaying.** Platform drafts 008, 009
  and 010 and cli draft 121. Spec 082 section 4 and spec 053 section 3.5
  ("nothing remote is accepted") stand: these operands are local operands of
  local verbs.

## 5. Resolved decisions

**2026-12-05: flags named for the state, not the act.** `--expect-*`
reads as what the caller saw, matches `--scope` and `--finding` in form, and
the same word works on both verbs of a pair. Positional digests, as
`override recover` takes them (spec 006 section 3.11.8), would change the
arity of verbs whose trailing words are a free-text reason.

**2026-12-05: `none`, not `absent`.** `override recover`'s `absent` names a
missing file; here the value names a state in which nothing is in force,
which `review show` renders as `none in force` and platform draft 010
section 3.5 calls "(or none)".

**2026-12-05: one reason word per operand, under the error kind `stale`.**
Spec 048 section 3.3's `stale-version` is the precedent for `stale-<what>`;
platform draft 010's "refused `stale`" is read as the error kind, which
spec 006 already has, and a host branching on the reason word learns which
binding moved.

**2026-12-05: expectations are checked first.** Every other refusal is an
answer about a state the caller did not see; the stale answer is the one
that says so, and it carries the current state the caller needs to redraw.

**2026-12-05: the attempt is its own operand.** `none` for acceptance and
decision reads the same on every unaccepted attempt; a hold meant for
attempt 2 must not be recorded on attempt 3.

**2026-12-05: the halt head is the latest halt or resume entry.** The run
record's head moves with every append of every run, so binding to it would
refuse almost every act made during a live attempt; `stop-confirmed` is the
supervisor's confirmation, not an operator's change. Platform draft 010
section 3.3 lists "the run record head" as the halt card's digest; this spec
supplies the narrower head and that draft should bind to it.

**2026-12-05: a queued expectation is rechecked by its applier, and a stale
one is recorded.** Spec 050's queue is the only way to halt while an attempt
runs, which is what the phone's Stop now does (platform draft 010 section
3.2). Refusing to queue would make the binding unusable exactly there;
dropping the request silently would leave the host unable to report
`refused` (cli draft 121 section 3.6). The record is kind `evidence`, which
no earlier fold reads, because a new `halt` subject would make every older
halt fold read the record as `halt-state-unreadable` and refuse `run`.

**2026-12-05: older binaries.** A request with `expectHalt` read by a binary
that predates this spec does not parse, so that supervisor fails closed
(spec 050: the attempt stops `interrupted`, `halt-state-unreadable`). A
review verb that predates this spec refuses an unknown flag as usage. A
`halt` or `resume` that predates it reads `--expect-halt <h>` as operator and
reason words. A caller must therefore pass the operands only to a binary
whose version it knows has them; cli draft 121 section 3.5 already reports
the binary version.

**2026-12-05: spec 003 is amended.** The stale record joins the run record,
whose subjects spec 003 section 3.3 governs, as spec 080's question records
did.

**Contradictions with ratified text.** None is resolved here. Spec 082's
`land` and `hold` against platform spec 005's approve and request-changes
(brief item 3) are untouched: the operands change neither word. The
one-live-attempt rule (cli 003 section 3.7, `F-10`), reviewer keys
(platform A-03) and memory (`F-08`) are not touched.

**2026-12-09: `review land` does not bind the verdicts.** The owner took
the recommendation: not now. An operand such as `--expect-verdicts` is added
when the phone can land over findings; until then platform draft 010's card
offers Land only with every verdict shown. The operands stay three, and the
decision record still lists every verdict considered and its standing.

**2026-12-09: one halt head per repository.** The owner took the
recommendation: not one per scope. A pause on `dispatch` makes a phone
resume of `run-admission` stale, and the person rereads and acts again; there
is one value to pass and one to show.

**2026-12-09: a relayed act always carries the operands.** The owner took
the recommendation: every relayed act (cli draft 121's worker) carries them,
and they stay optional at the desk. The phone's B-7 holds on the host, and a
person typing at the desk keeps today's verbs.

**2026-12-19 (implementation): an unreadable candidate reference refuses
before the comparison.** `--expect-acceptance` and `--expect-decision` read
the candidate reference as `review show` does; where it cannot be read, the
verb refuses `candidate-unreadable` as that read does, since no caller saw a
value to pass. `--expect-attempt` alone reads nothing more.

**2026-12-19 (implementation): the stale record carries the request's
time and is written once.** `halt-request-stale` is timestamped with the
request's `at`, as the entry it replaces would have been. A request whose
file outlived its stale record (one naming its file and time) is only
removed when next drained, as spec 050's replay guard does for an entry.

## Verification

The implementing change adds tests under the verbs' existing suites
(`crates/statecraft-cli/tests/` and `crates/statecraft-run/tests/local_halt.rs`)
for every row of section 3.7, and its verification block names them.

```verify:cli
cargo test -p statecraft-cli --locked --test review_decision expect
cargo test -p statecraft-run --locked --test local_halt
cargo test -p statecraft-cli --locked --test local_halt expect_halt
```
