---
id: "104-review-not-started"
title: "A hosted review that has not started yet is pending, not absent, for a bounded window after its head was committed"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends spec 062. The first unattended loop run stopped `delivery-unreviewed`
  about ten seconds after `land open`: the hosted review's workflow run did
  not exist yet, `review status` read `absent`, `no-run`, and `land record`
  wrote `unreviewed`. A head with no statecraft-ci run and no review check
  run, committed fewer than 600 seconds before the read, now reads `pending`
  with reason `not-started`. Every reader of spec 062 follows without change:
  `land record` appends nothing, `land status` reads `running`, and the loop
  waits within `wait_seconds`. A review that never starts reads `absent`
  once the window is spent, and is `unreviewed` as before.
amends:
  - "062-review-verdict-status"
extends:
  # The one read and the one rule: `review status` and every verb that reads
  # a review through it.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
  # The scripted `gh` of the CLI tests answers the commit read.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "006-command-surface"
  - "062-review-verdict-status"
  - "063-land-verbs"
  - "083-loop-driver"
  - "087-rework-after-failed-delivery"
obligations:
  - id: "R-1"
    kind: requirement
    text: "When review status finds no counting check run, no statecraft-ci run at the head and no statecraft-ai-review check run at the head, it reads the head commit's committer date; if the read's own time is at or after that date and fewer than 600 seconds after it, the outcome is pending with reason not-started, exit 2; otherwise it is absent with reason no-run, as before."
    anchor: "3-1-the-start-window"
  - id: "R-2"
    kind: requirement
    text: "The commit is read only in that case; a committer date that is missing or does not parse is a failed read, exit 4, and a date later than the read's own time never extends the window."
    anchor: "3-1-the-start-window"
  - id: "I-1"
    kind: invariant
    text: "Every other outcome and reason of spec 062 section 3.4 is decided as before and in the same order: a review job not yet ended is pending with no reason, and mismatched-record, cancelled and failed are absent whatever the head's committer date."
    anchor: "3-2-what-does-not-change"
  - id: "I-2"
    kind: invariant
    text: "A review that never starts is bounded: the first read after the window is spent answers absent, no-run, so land record records unreviewed and the run is a person's, as spec 087 section 3.3 places it."
    anchor: "3-3-what-follows"
  - id: "V-1"
    kind: verification
    text: "A head with no run committed within the window is pending, not-started, and once the window is spent or under a future date absent, no-run; a mismatched record does not read the commit; land record within the window answers open and appends nothing, and after it records unreviewed; the loop waits on such a pull request until wait_seconds is spent, stops waiting, and the next invocation after the window stops operator-required, delivery-unreviewed."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/review_status.rs"
      - "crates/statecraft-cli/tests/review_status.rs"
      - "crates/statecraft-cli/tests/land.rs"
      - "crates/statecraft-cli/tests/loop_run.rs"
---

# 104: A hosted review that has not started yet is pending

## 1. Purpose

Spec 062 section 3.3 reads a head with no counting check run and no
statecraft-ci run at all as `absent`, reason `no-run`: "no run will produce
one". That is true of a head the workflow will never run on, and false for
the seconds after a push, before GitHub has created the workflow run.

The first unattended `loop run` met the second case. `land open` delivered
the pull request; about ten seconds later the driver's `land record` read
the review of the delivered head as `absent`, spec 087 section 3.2 wrote a
`delivery-result` of `unreviewed`, and `review show` answered `operator`,
`delivery-unreviewed`. The run stopped for a person while its review was
about to start, and the record of that head says it was never reviewed.

## 2. Territory

No file is claimed. The rule lives in `review status`'s read in
`crates/statecraft-home/` (spec 002's), which `land record`, `land status`,
`land arm` and `land wait` all call. The CLI tests in `crates/statecraft-cli/`
(spec 006's) gain the commit read in their scripted `gh`.

## 3. Behavior

### 3.1 The start window

Spec 062 section 3.3 item 3 gains one step before its last answer. When no
check run counts, no statecraft-ci run is at the head, and no
`statecraft-ai-review` check run is at the head (so the answer would be
`absent`, `no-run`), the verb reads the head commit once,
`repos/<repo>/commits/<head>`, and takes its committer date as GitHub
reports it.

| The read's own time, against the committer date | Outcome | Reason | Exit |
|---|---|---|---|
| At or after it, and fewer than 600 seconds after it | `pending` | `not-started` | 2 |
| 600 seconds or more after it | `absent` | `no-run` | 2 |
| Before it (a date in the future) | `absent` | `no-run` | 2 |

The 600 seconds are the **start window**, fixed here; no configuration
member supplies or changes it. A committer date that is missing or does not
parse is a read that failed, exit 4, as any other malformed answer is.

The window is measured from the head's committer date because that is the
one time GitHub answers for the head itself, and for every head this
product delivers it is the time the commit was built, seconds before its
push: `land open` builds its delivery, redelivery and completion commits
with the operator's own clock (spec 082 section 3.9, spec 087 section 3.5,
spec 085). For a head someone else pushed, an old date shortens the window
to nothing, which is the answer spec 062 gave before; a future date is not
trusted and does not lengthen it.

The answer's `reason` member, which spec 062 section 3.3 item 5 sets for
`absent` and `stale`, is also set for this `pending`: `not-started`. A
`pending` read from a review job not yet ended keeps no reason.

### 3.2 What does not change

The order of spec 062 section 3.3 item 3: a review job not yet ended is
`pending` first; check runs naming another pull request or head are
`absent`, `mismatched-record`; a review job that ended decides `cancelled`
or `failed`. None of these reads the commit, and none depends on a date.
`review status` still never writes, waits or retries: it makes one more
read in one case, and answers once.

### 3.3 What follows

Each reader of `review status` already treats `pending` as a review that has
not ended, so none changes:

| Reader | Within the window | After it, with still no run |
|---|---|---|
| `land record` (spec 087 section 3.2 item 2) | Appends nothing; exit 1, `open`, `outerResult` null. | `absent`: one `delivery-result` of `unreviewed`. |
| `land status` (spec 063) | `running`, review pending. | `fix`, review absent, as before. |
| `land wait --until changed` (spec 063) | The review word is `pending`. | The word moves to `absent`: a change. |
| `land arm` (spec 063 section 3.3) | Refused, as for any review not `no-findings`. | The same. |
| The loop driver (spec 083 section 3.6) | `running`: `land wait` for what is left of `wait_seconds`, then `land record` again; a spent wait stops `waiting`. | `land record` records `unreviewed`; `next` is `operator`, `delivery-unreviewed`. |

So a review that has not started holds the run at `land` for at most the
window, and the loop's existing wait covers it: with `wait_seconds` above
the window, the `changed` wait ends when the review starts or when the
window lapses; below it, the invocation stops `waiting` and the next one
re-enters at `land record`. A review that never runs is `unreviewed` at the
first `land record` after the window, and reaches a person as spec 087
section 3.3 has it.

A person running `land record` by hand inside the window gets `open` with
no outer result, which is true: the review has not ended. `review status`
names why, `pending`, `not-started`.

### 3.4 The amended spec

Spec 062 sections 3.3 and 3.4: the `pending` row of section 3.4 also covers
a head with no statecraft-ci run committed within the start window, with
reason `not-started`, and the `no-run` reason of `absent` (its R-7) covers
such a head only once the window is spent. Spec 087's rule that `pending`
appends nothing, spec 063's reading of a pending review as `running` and
spec 083's waiting rule are relied on unchanged, so none of them is
amended. No acceptance command of spec 062 is replaced, so this spec
declares no `amends_verification`.

## 4. Out of scope

- Re-running a review, or starting a workflow that did not run.
- Telling a workflow disabled, filtered by paths or awaiting approval apart
  from one not yet created. Each reads `pending` for the window and
  `absent` after it, which is a person's.
- A configurable window.

## 5. Resolved decisions

**2026-12-04: the rule lives in `review status`.** `land record` is not the
only reader that mistook a review not yet started for one that will not
run: `land status` reads the same `absent` as `fix`, so a `land record`
that merely appended nothing would have sent the loop to `delivery-failed`
instead of `delivery-unreviewed`. Placing the rule where `absent` is
decided changes one spec and makes every reader agree.

**2026-12-04: rejected, a window on the delivery record, as long as
`loop.wait_seconds`.** `land record` could append nothing for `absent`
while its own `delivery` record is younger than the loop's wait. The record
is this product's own and needs no GitHub read, but it amends spec 087 for
the record, spec 063 for `land status` (which knows no delivery record),
and makes a hand run of `land record` depend on the loop's configuration,
which a project that lands by hand need not declare.

**2026-12-04: rejected, a rule with no clock.** Reading `absent` as pending
while nothing at all has reported at the head is clock-free, and in a
repository whose only workflow never runs it never ends: the review would
read `pending` for ever and the run would never reach a person as
`unreviewed`. A bound needs a time, so the time is the head's own.

**2026-12-04: rejected, the pull request's dates.** `created_at` does not
move on a redelivery to the same pull request, and `updated_at` moves on a
comment or a label, so neither dates the head.

**2026-12-04: 600 seconds.** GitHub creates a workflow run for a pushed head
within seconds; ten seconds was enough to meet the defect. The window is
long enough to cover a delayed creation and short beside the loop's
`wait_seconds` (3600 in this repository), and it is a constant because no
project has a reason to judge a review that never started later or sooner.

**2026-12-04: implementation.** `review_status::status_at` takes the read's
time; `status` passes the system clock's, so no caller changes.
`within_start_window` reads the commit only where the answer would be
`absent`, `no-run`. The CLI tests' scripted `gh` answers the commit read
with a date long past unless a test sets one, so every earlier test that
meant "no review ran" still reads `absent`. The live proof is the next
delivery of an unattended `loop run`.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --locked --lib review_status::tests::start_window_
cargo test -p statecraft-cli --locked --test review_status not_started_
cargo test -p statecraft-cli --locked --test land record_outer_not_started_
cargo test -p statecraft-cli --locked --test loop_run review_not_started_
```
