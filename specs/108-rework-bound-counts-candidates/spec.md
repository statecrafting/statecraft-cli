---
id: "108-rework-bound-counts-candidates"
title: "The rework bound counts the attempts that produced a candidate, not every attempt"
status: approved
implementation: complete
created: "2026-12-05"
summary: >
  Amends specs 082 and 087. The first unattended run spent its whole rework bound on
  three attempts that produced nothing to review: one refused, one
  interrupted and one completed with no candidate. review show then printed
  attempt 4 of at most 3, and the first real candidate could not be reworked.
  An attempt now counts against rework.max_attempts only when its outcome
  records a committed candidate, so the bound limits the candidates a run
  may put up for review, the first and its reworks, and a dead attempt
  spends none of it.
amends:
  - "082-judges-and-decision"
  - "087-rework-after-failed-delivery"
extends:
  # Whether an attempt counts against the bound, read from its outcome.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: corrective }
  # The account's count, which now means the counted attempts.
  - { spec: "082-judges-and-decision", unit: { kind: directory, path: "crates/statecraft-review/" }, nature: corrective }
  # `review show` and `run --rework` pass the counted number.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
depends_on:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "082-judges-and-decision"
  - "084-the-run-commits-the-candidate"
  - "087-rework-after-failed-delivery"
  - "106-loop-stop-and-operator"
obligations:
  - id: "R-1"
    kind: requirement
    text: "An attempt counts against rework.max_attempts exactly when its outcome is completed and records a candidate whose state is committed, or completed with no candidate member at all; an attempt that is live, failed, refused, interrupted or cancelled, or completed with a candidate in any other state, does not count."
    anchor: "3-1-which-attempts-count"
  - id: "R-2"
    kind: requirement
    text: "run --rework refuses rework-bound when the counted attempts of the run are at least rework.max_attempts, and review show answers operator, rework-bound, on that same count, both for a hold before delivery and for a hold on a failed delivery."
    anchor: "3-2-every-reader-of-the-count"
  - id: "R-3"
    kind: requirement
    text: "review show --json reports the counted number as attempts.count beside attempts.bound, and the latest attempt's ordinal as attempt; its text names both, as attempt N, C of at most M counted."
    anchor: "3-2-every-reader-of-the-count"
  - id: "I-1"
    kind: invariant
    text: "No flag, no policy value and no count of dead attempts raises the bound past 3: a run puts at most rework.max_attempts committed candidates up for review."
    anchor: "3-1-which-attempts-count"
  - id: "V-1"
    kind: verification
    text: "An attempt counts only for a completed outcome with a committed candidate or no candidate member; a run of three dead attempts and then a held candidate reads attempt 4, 1 of at most 3 counted, answers rework and admits a rework; a run of three held candidates still refuses rework-bound."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/attempt.rs"
      - "crates/statecraft-cli/src/decision.rs"
      - "crates/statecraft-cli/src/application.rs"
---

# 108: The rework bound counts the attempts that produced a candidate, not every attempt

## 1. Purpose

Spec 082 section 3.8 refuses a rework `rework-bound` unless "the run has
fewer attempts than `rework.max_attempts`, counting every attempt whatever
appended it". Its account (section 3.11) and `review show` read the same
count. The bound is meant to limit how many times a run's work is put up for
review: the first candidate, then each rework of a held one. Counting every
attempt also spends it on attempts that put nothing up.

The first unattended `loop run` shows the cost. Its run
`091-provider-qualify` had attempt 1 refused at startup admission, attempt 2
interrupted, attempt 3 completed with no candidate, and attempt 4 the first
with one. `review show` printed `attempt 4 of at most 3`, and a rework of
that first real candidate was refused `rework-bound`: three attempts that no
judge or operator ever read had used the whole bound.

The owner decided on 2026-12-05 that only attempts that count as review
rounds spend the bound. That changes what spec 082 section 3.8 requires, so
it is this amendment.

## 2. Territory

No file is claimed. The attempt and its outcome are
`crates/statecraft-run/` (spec 003's), the account
`crates/statecraft-review/` (spec 082's), and `review show` and
`run --rework` `crates/statecraft-cli/` (spec 006's).

## 3. Behavior

### 3.1 Which attempts count

An attempt counts against `rework.max_attempts` when it produced a candidate
a review can decide on. The record already says which attempts did: spec 084
section 3.6 writes the candidate on the attempt's outcome, with a `state`.
An attempt counts exactly when:

- its outcome is `completed`, and
- its outcome's `candidate` member reads `committed`, or the outcome has no
  `candidate` member.

Every other attempt does not count: one with no outcome yet, one that ended
`failed`, `refused`, `interrupted` or `cancelled` (spec 084 builds no
candidate for those), and one that completed with a candidate `empty`,
`unreadable`, `base-differs` or `not-built`, for which `accept` records
`not-attempted`, `no-candidate` (spec 084 section 3.7).

A completed outcome with no `candidate` member was concluded before spec 084;
`accept` identifies its candidate from the private branch, as that section
says, so it counts as it did before. Nothing is inferred for it beyond what
spec 084 already reads.

The count is over every attempt of the run, whatever appended it, as before:
a rework, a retry (spec 048) and a plain `run` are counted by the same rule.
What changes is which attempts are counted, not which are looked at. The
bound's values are unchanged: 1 to 3, default 3, and nothing raises it past
3. A run therefore puts at most `rework.max_attempts` committed candidates up
for review, the first and its reworks.

### 3.2 Every reader of the count

One count, computed by the rule of section 3.1 from the run record, is read
everywhere the bound is:

| Reader | What it does with the count |
|---|---|
| `run --rework` (spec 082 section 3.8) | refuses `rework-bound` when the count is at least the bound, naming the count and the bound. Its other refusals and their order are unchanged. |
| The account (spec 082 section 3.11) | answers `operator`, `rework-bound` for a hold that carries findings when the count is at least the bound, and `rework` under it; the same for a hold on a failed delivery (spec 087). |
| `review show --json` | `attempts.count` is the count; `attempts.bound` is the bound. |
| `review show` text | `run <id> attempt <n>, <count> of at most <bound> counted`, where `<n>` is the latest attempt's number. |

`attempts.count` keeps its name and changes its meaning: it was the number
of attempts the run has and is now the number that count against the bound.
That is the one wire change. `attempt` is still the latest attempt's number,
so a reader that wants the ordinal reads it there. No field is added.

`review decide`, `review land` and `review hold` do not read the count.
Redelivery (spec 087 section 3.5) counts deliveries, each of which is a
committed candidate's, and a rework is admitted only under the bound, so no
delivery count can exceed the attempts counted here; it is unchanged.

### 3.3 Dead attempts are not unbounded work

Dead attempts no longer spend the bound, and nothing here bounds them
instead. They are not a new risk. A rework is admitted only from a hold on
the latest attempt, so a dead attempt cannot be reworked. In the unattended
loop, an attempt that ended `failed`, `refused`, `interrupted` or `cancelled`
makes `review show` answer `operator`, `attempt-not-completed` (spec 106
section 3.1), and the driver stops on it and invokes nothing after the step
that appended it; a completed attempt with no candidate is answered by
`accept` with `not-attempted`, and the driver stops `not-accepted`. So the
loop appends at most one dead attempt before it stops, and only an operator
appends another.

### 3.4 The amended specs

Spec 082 section 3.8's fourth refusal reads, with this spec: the run has
fewer counted attempts (section 3.1) than `rework.max_attempts`. Section
3.11's `attempts` member of `review show --json` is the count of section
3.2. Spec 087 section 3.4 restates the same bound for a rework of a
delivered candidate, and reads it with this spec the same way; its section
3.3 table's "under the bound" and "at the bound" are this count. No
acceptance command of either spec is replaced, so this spec declares no
`amends_verification`.

## 4. Out of scope

- Bounding operator retries. `run` after a dead attempt is an operator's act
  and was never bounded by `rework.max_attempts`.
- Counting judge sessions or deliveries differently. `judge-attempts-exhausted`
  (spec 082 section 3.3) and spec 087's delivery count are unchanged.
- Raising the bound past 3.

## 5. Resolved decisions

**2026-12-05: the owner's decision.** Only attempts that count as review
rounds spend the bound, and an attempt counts when it produced a committed
candidate. The alternatives, raising the bound or excluding only refused
attempts, either weaken the bound or leave interrupted and empty attempts
spending it.

**2026-12-05: the displayed number.** The text and `attempts.count` show the
counted number, because the bound is compared with it; the ordinal stays in
`attempt` and in the text's `attempt <n>`. Run 091's shape now reads
`attempt 4, 1 of at most 3 counted`.

**2026-12-05: implementation.** `Attempt::counts_toward_rework_bound` reads
the rule of section 3.1 from the folded outcome and its `candidate` member,
and `Run::counted_attempts` counts it. `review show` and `run --rework` load
that count once (`decision::load`) and pass it to the account and to
`rework::admit`, whose refusal names it. The regression test replays a
denied stream, an `api_error` stream and a session that leaves the base
unchanged, then a held candidate; with the old count it reads
`{"count": 4, "bound": 3}` and answers `rework-bound`, as the live run did.
Redelivery and the loop driver are unchanged (sections 3.2 and 3.3).

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-run --locked --lib attempt::tests::counted_
cargo test -p statecraft-cli --locked --test review_decision counted_
cargo test -p statecraft-cli --locked --test review_decision rework_carries_the_findings_to_a_new_attempt_and_is_refused_at_the_bound
```
