---
id: "083-loop-driver"
title: "One verb takes the next ready spec from run to merged pull request, repeats, and stops in a named state when a person is needed"
status: approved
implementation: pending
created: "2026-12-03"
summary: >
  Amends specs 002, 003, 006, 050 and 082. Specs 080 and 082 give the verbs
  of an unattended build: a run under a work order, judges, a decision, a
  rework, a delivered pull request. Nothing strings them together or keeps
  going. This spec adds `loop run`: it reads `work list`, takes the first
  ready spec in the producer's order, starts a run under a work order the
  project committed, then follows `review show`'s `next` word one verb at a
  time until the pull request is merged and recorded, fast-forwards the base
  and takes the next spec. It decides nothing itself: every decision is one
  an existing verb already makes, and the driver only sequences them. It
  stops in a closed vocabulary, appends a record of every step with its exit
  code, and a later invocation continues from the record without repair.
amends:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "050-local-halt"
  - "082-judges-and-decision"
# The dependency lines the implementation changes, each named here beside the
# change that makes it (spec 044 section 3.3 as spec 072 reads it):
# "crates/statecraft-loop/Cargo.toml" takes serde, and serde_json for its
# tests, at the versions the lockfile already holds;
# "crates/statecraft-run/Cargo.toml" and "crates/statecraft-cli/Cargo.toml"
# take the loop crate by path; "Cargo.lock" gains those edges and no package.
# The crate this spec owns (section 2).
establishes:
  - { kind: directory, path: "crates/statecraft-loop/" }
extends:
  # `nextReason` and the further states of `next: operator`.
  - { spec: "082-judges-and-decision", unit: { kind: directory, path: "crates/statecraft-review/" }, nature: additive }
  # The loop records and their fold, the loop lock, the base fast-forward and
  # the `dispatch` halt scope consulted by a dispatcher.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The `loop` member of the project block.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # `loop run`, `loop show`, and the entry points the driver reaches each
  # verb through.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # `loop show` reads whether a stop is settled from the publisher's own fold.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "048-run-operations"
  - "050-local-halt"
  - "062-review-verdict-status"
  - "063-land-verbs"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
  - "084-the-run-commits-the-candidate"
  - "085-delivery-completes-the-spec"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The driver performs a step only by invoking an existing verb through the entry point that verb's command binding calls, chosen from the fixed step table by the next word review show reports or the action land status reports; it holds no rule of its own about a candidate, a verdict, a decision or a pull request."
    anchor: "3-5-the-step-table"
  - id: "R-2"
    kind: requirement
    text: "loop run refuses, performing no step, when the project is not armed, a halt denies run admission or dispatch, the base holds no loop member, an attempt is live or unresolved, another invocation holds the loop lock, or it is invoked inside a run attempt; no flag and no default supplies a missing configuration member."
    anchor: "3-3-admission"
  - id: "R-3"
    kind: requirement
    text: "The spec taken is the first row of work list's admitted ready set in the order the producer's plan gives, restricted to the named specs when any is named; the driver skips no row, reorders none, and starts no run for a spec whose latest run is not ended."
    anchor: "3-4-the-pick"
  - id: "R-4"
    kind: requirement
    text: "Every invocation ends in exactly one stop word from the closed set of section 3.8, with a reason from that word's closed set, and leaves every run in a state review show describes."
    anchor: "3-8-stops"
  - id: "I-1"
    kind: invariant
    text: "The driver never arms a project, answers a question, records an operator's decision, approves an Environment, merges, bypasses a merge queue, force-pushes, lifts a halt or raises a bound, and it invokes no writing verb a second time while the run's version and next word are unchanged."
    anchor: "3-11-what-the-driver-never-does"
  - id: "R-5"
    kind: requirement
    text: "Each step is bracketed in the repository's record by a loop-step intent durable before the verb is invoked and an outcome naming the verb's exit code and the last record it appended; each iteration closes with a loop record naming the spec, the run, its steps, how it ended and every human act the run's record holds."
    anchor: "3-9-the-loop-record"
  - id: "R-6"
    kind: requirement
    text: "An invocation started after another was killed at any point closes the step that was left open as abandoned, reads next again and continues from it; it repeats no step whose effect the record shows done and starts no second run for a spec that has an unended one."
    anchor: "3-10-resuming"
  - id: "R-7"
    kind: requirement
    text: "The driver changes the operator's checkout only by fast-forwarding the default branch to the fetched remote head, and only when that branch is checked out, no tracked file is modified and the remote head descends from the local one; every other state stops the loop and changes nothing."
    anchor: "3-7-the-base"
  - id: "R-8"
    kind: requirement
    text: "A delivered pull request whose required check failed, whose hosted review is not no-findings, or which waits for the owner's review-exception stops the loop with that state named; the driver starts no rework for it, pushes nothing to its branch and opens no second pull request."
    anchor: "3-12-a-failed-pull-request"
  - id: "V-1"
    kind: verification
    text: "With a fake provider, a local bare repository as origin and a scripted gh, one invocation takes a ready spec to a merged and recorded pull request with no human act in its loop record and takes the next; it stops idle, at the bound, on each operator-required reason, on a halt, on a refusal, on a failed delivery and unarmed, naming each; killed after each step and started again it repeats none; with no loop member committed it refuses."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/record.rs"
      - "crates/statecraft-land/src/lib.rs"
      - "crates/statecraft-cli/src/commands.rs"
---

# 083: The loop driver

## 1. Purpose

Spec 082 section 4 leaves one thing out by name: the driver. After specs 080
and 082 an operator can type `work list`, `run`, `accept`, `review run`,
`review decide`, `land open`, `land wait`, `land arm` and `land record` in
that order and get a merged pull request that no person wrote, read or
opened. Typing them is the remaining human step, and it is the one that
decides nothing: each verb already refuses what it must, and `review show`
already says which comes next.

This spec is the verb that types them. It is deliberately the dullest
component in the product. It has no opinion about a candidate, no retry
policy, no ordering heuristic and no way to say yes to anything. Where the
record gives grounds to continue it continues, and where it does not it
stops and names the state, so that the person who is called is called for a
decision and never for a keystroke.

The aim it serves is the owner's: this product and spec-spine building the
Statecraft platform from its specs, with a person asked only when the
product cannot decide.

## 2. Territory

- `crates/statecraft-loop/`, a new crate this spec owns: the step table, the
  stop vocabulary, the shape of the loop records, and the driver as one
  library operation over a trait that performs a step. It launches nothing
  and reads no GitHub; `crates/statecraft-cli/` supplies the steps.
- `crates/statecraft-run/` (spec 003's, extended): the two record subjects
  of section 3.9 and their fold, the loop lock, the fast-forward of section
  3.7, and the `dispatch` scope read by a dispatcher.
- `crates/statecraft-environment/` (spec 002's, extended): the `loop` member
  of the project block.
- `crates/statecraft-cli/` (spec 006's, extended): the two bindings.

## 3. Behavior

### 3.1 The verbs

```
statecraft-cli loop run <path> <operator> [--max-runs <n>] [--spec <id>]... [--json]
statecraft-cli loop show <path> [--json]
```

| Verb | Does |
|---|---|
| `loop run` | Repeats the iteration of sections 3.4 to 3.7 until a stop of section 3.8. |
| `loop show` | Folds the loop records of section 3.9: each invocation, its iterations, their steps and how each ended. Writes nothing. |

`<operator>` names who started the invocation, as every operator act in this
product names one. It is recorded in each loop record and passed as
`--operator` to each `run` the invocation starts. A schedule that invokes the
verb names itself there; the name is a statement of who dispatched, and it is
never read as an operator's decision about a candidate.

`--max-runs` lowers the configured bound for one invocation and never raises
it (spec 002 section 3.16: a run choice outside a constraint is refused).
`--spec` restricts the pick of section 3.4 to the named specs. There is no
flag that selects a work order member, skips a step or changes a wait: those
are committed values (section 3.2).

### 3.2 Configuration

The project block of the committed `.statecraft/environment.json` carries
the loop's values, beside `commands`, `ask` and `review`:

```json
"project": { "loop": {
  "max_runs": 5,
  "wait_seconds": 3600,
  "work_order": { "mode": "worktree", "budget_seconds": 1800, "review": ["acceptance", "spec-conformance"], "judges": 1 }
} }
```

| Member | Values | Absent |
|---|---|---|
| `max_runs` | 1 to 50: the iterations one invocation may begin | refused |
| `wait_seconds` | 60 to 86400: how long one invocation waits on one delivered pull request | refused |
| `work_order` | An object; each member below is optional | refused |
| `work_order.adapter` | A ratified adapter name | spec 080's default |
| `work_order.mode` | `worktree`, `ask` | spec 080's default |
| `work_order.budget_seconds` | As spec 080 section 3.1 bounds it | spec 080's default |
| `work_order.question_expiry_seconds` | As spec 080 section 3.1 bounds it | spec 080's default |
| `work_order.review` | Check names spec 080 section 3.8 and spec 082 section 3.2 admit | spec 080's default |
| `work_order.judges` | 1 to 3 | spec 082's default |

Only the committed project layer supplies `loop`, as it alone supplies
`commands`, `ask` and `review`. It is read at the commit the next run will
take as its base (section 3.7) and never from a candidate, and the
declaration it lives in is a member of the authority set (spec 005 section
3.3), so a candidate that edits it is an authority change that spec 082's
policy never lands.

Nothing is guessed. An absent `loop` member, or one without `max_runs`,
`wait_seconds` or `work_order`, refuses the verb `not-configured`, naming
the member. An empty `work_order` object is a stated value: it says the
project takes the defaults specs 080 and 082 fix, and each such member is
recorded as defaulted. A malformed member, an unknown member, or a value
outside its range refuses and names the entry. These are values; which step
follows which, and what stops the loop, are fixed here and no member changes
them.

The driver builds the argument vector of `run <path> <spec-id>` from
`work_order` and from nothing else: one flag per member present, plus
`--operator`. `run` validates them as it validates an operator's, and what
the run was dispatched under is its own recorded work order (spec 080
section 3.1), whose digest the loop record repeats.

### 3.3 Admission

`loop run` checks these before any step, in this order, and refuses at the
first that fails (exit 2), appending nothing:

| Condition | Stop and reason |
|---|---|
| It is not inside a run attempt (`STATECRAFT_RUN_ID` or `STATECRAFT_ATTEMPT` set, as spec 063 section 3.9 reads them). | `refused`, `inside-run-attempt` |
| The project is registered and armed (spec 002 section 3.1). | `not-armed` |
| No halt denies `run-admission` or `dispatch` (spec 050). | `halted`, naming the scope, the operator and the reason |
| The base's declaration carries a well-formed `loop` member. | `not-configured` |
| No other invocation holds the loop lock. | `refused`, `loop-held` |
| No attempt is live, and no attempt is unresolved under spec 003 section 3.6. | `refused`, `live-attempt`, naming it |

The **loop lock** is one advisory lock per registered repository, in the
product home beside the chain and the repository lock, held for the life of
the invocation and released by the operating system when the process ends.
It is not the repository lock of spec 003 section 3.1.4 rule 7: each verb
the driver invokes takes that one itself, for its own write.

The halt state is folded again before every step. A halt of `run-admission`
or `dispatch` engaged while the loop runs stops it before the next step with
`halted`. The step in flight ends as spec 050 section 3.4 ends it; the
driver does not cancel anything.

### 3.4 The pick

An iteration begins with the base step of section 3.7. Then:

1. **Delivered runs first.** Each run whose `next` is `land` or `record`,
   oldest first, is carried to its end by section 3.6 before anything is
   picked. A merged pull request the record does not yet know about is the
   one state in which the ready set is wrong about what is finished. With
   `--spec`, only runs for the named specs.
2. **Read the ready set.** `work list`, as an operator reads it: spec 003
   section 3.1's join, with the lifecycle policy and any recorded override
   applied. A refusal of that read stops the loop `refused` with its reason.
3. **Take the first admitted row**, in the order the producer's plan gave
   the rows, restricted to the `--spec` ids when any is given. An excluded
   row (a `draft` the policy does not admit) is not a candidate and is not
   an obstacle. No admitted row: stop `idle`.
4. **Look at that spec's latest run**, by the order of the record:

   | Latest run | The driver |
   |---|---|
   | None | Starts one: the `run` of section 3.2. |
   | `next` is neither `done` nor `closed` | Continues it from `next`, whoever started it and whatever step a person performed on it meanwhile. It runs under the work order it was dispatched with. |
   | `next` is `done` | Stops `operator-required`, `still-ready`: the pull request merged, the base holds the merge, and the producer still offers the spec. The driver does not build a spec twice to find out why. |
   | `next` is `closed` | Stops `operator-required`, `closed`: somebody closed the pull request unmerged. A new run for that spec is a person's `run`, which the next invocation then continues. |

What takes a merged spec out of the ready set is spec 085: under a committed
`review.completion` of `delivery`, `land open` delivers the mark with the
candidate, so the merge the base step fast-forwards to holds it and `work
list` no longer offers the spec. `still-ready` is then reached only where
spec 085 says delivery does not complete: the policy is `owner` or absent,
the spec is built by several pull requests, or its section 3.3 named another
unmet condition. A person completes that spec, and the driver marks nothing.

The driver has no other ordering rule. It does not skip a spec that needs an
operator to try the one after it: two ready specs may claim overlapping
territory, and the report that says whether they do is what reopens
parallelism (section 4), not something a driver may assume.

### 3.5 The step table

After every step the driver reads `review show <path> <run-id> --json` and
takes the row its `next` names. This table and section 3.6 are the whole of
the driver's sequencing:

| `next` | Step | Verb invoked |
|---|---|---|
| (no run) | `run` | `run <path> <spec-id>` with the flags of section 3.2 |
| `accept` | `accept` | `accept` for the run's latest attempt |
| `judge` | `judge` | `review run <path> <run-id>` |
| `decide` | `decide` | `review decide <path> <run-id>` |
| `rework` | `rework` | `run <path> <spec-id> --rework <run-id>` |
| `deliver` | `deliver` | `land open <path> <run-id>` |
| `land`, `record` | section 3.6 | |
| `done` | none | The iteration ends `done`; the next begins. |
| `closed` | none | Stop `operator-required`, `closed`. |
| `operator` | none | Stop `operator-required`, with `review show`'s `nextReason` (section 3.14). |

What follows a step is decided by its exit code and by nothing in its
output:

| Exit | The driver |
|---|---|
| 0 or 1 | Reads `next` again. A finding (a failed acceptance, a `findings` verdict, a `hold`) is that verb's answer, and what it means for the run is what `review show` says next. |
| 2 | Stops `refused`, carrying the verb and its reason word. |
| 3 or 4 | Stops `failed`, carrying the verb and its exit code. |

Three rules bound the table:

1. **One entry point.** A step is the verb, reached through the entry point
   its command binding calls (spec 006 section 3.2), with the argument
   vector the step record names. The driver contains no second
   implementation of any part of a verb and reads no file a verb owns.
2. **Progress.** The run's version is the count of records about it (spec
   048 section 3.3). If a step returns 0 or 1 and both the version and
   `next` are what they were before it, the driver stops `failed`,
   `no-progress`, and does not invoke the verb again. A verb that wrote
   nothing and moved nothing would otherwise be called for ever.
3. **No retry of its own.** A bound on repetition is the invoked verb's:
   `review run` runs a `no-verdict` slot at most three times and then
   refuses (spec 082 section 3.3), `run --rework` refuses at the attempt
   bound (section 3.8 there), and the driver reaches those refusals and
   stops on them. It never calls spec 048's `attempt.retry` or
   `attempt.continue`: an attempt that did not complete is `next:
   operator`.

Between `run` and `accept` there is no step. The candidate `accept` reads is
the commit the supervisor built when the attempt completed (spec 084), so
the driver commits nothing and stages nothing. A completed attempt that
changed nothing has an empty candidate; `accept` answers `not-attempted`
for it, which is `next: operator`, `not-accepted`.

A candidate that acceptance reports as an authority change is never
accepted on its own suite (spec 005 section 3.3), so no judge runs and no
policy decides: `next` is `operator`, `authority-change`, and the driver
stops there. It does not run `accept` again, start a retry or a rework, or
try the next spec. Constitution VII has a person decide an authority
change, and what that person does (land it by hand, or start a new run) is
theirs.

A question raised during a `run` or a rework (spec 080 section 3.4) is not a
stop: the driver is inside that verb, the question is open in the run
record, and an operator answers it with `run answer` from elsewhere. The
driver never answers. A question nobody answers ends the attempt
`interrupted` (spec 080 section 3.6), which is `next: operator`.

### 3.6 The land stage

Spec 082's `review show` reads the local record only, so `land` and `record`
are one state to the driver, entered the same way:

1. `land record <path> <run-id>`, then `next` is read as after any step.
   The verb's exit 1 covers both `open` and `closed` (spec 082 section
   3.11), and the driver does not read its output to tell them apart: a
   pull request that merged was recorded and `next` is `done`; one that was
   closed was recorded and `next` is `closed`; one still open appended
   nothing, `next` is unchanged, and the driver continues at 2.
2. `land status --json`, and from it the one row whose pull request is the
   delivered one. No such row means the pull request is no longer open: go
   to 1.

   | Action for that pull request | The driver |
   |---|---|
   | `arm` | `land arm <pr> --head <delivered head>`, then 1. |
   | `running` | `land wait <pr> --until changed --timeout <remaining>`, then 1. |
   | `merging` | `land wait <pr> --until landed --timeout <remaining>`, then 1. |
   | `approve` | Stop `operator-required`, `review-exception`: the hosted review reported findings and the run waits on the owner's Environment. |
   | `fix`, `hazard` | Stop `delivery-failed`, carrying the action and the detail `land status` gave (section 3.12). |
   | `update`, `retarget`, `stacked`, `draft` | Stop `operator-required`, `land-<action>`. `land open` produces none of these states; a person or the default branch moving did. |

3. `--head` is the `head` the `delivery` record names (spec 085 section
   3.5): the completion commit when delivery made one, otherwise the
   delivered commit. A pull request whose
   head is anything else was pushed to by someone, and `land arm` refuses it
   `stale`; the driver stops `refused` on that as on any refusal.
4. A `land arm` that exits 2 is followed by one more read of `land status`.
   If the action is no longer `arm`, the table above decides; if it still
   is, stop `refused` with the arm's reason.
5. `<remaining>` is `wait_seconds` less the time this invocation has already
   waited on this pull request. When it is spent the driver stops `waiting`.
   Nothing is wrong: the pull request is in flight, and the next invocation
   re-enters at 1.
6. The driver reads `land status` at most once a minute for one pull
   request. That bound is this spec's: spec 063 sets none for `land status`,
   and its section 3.2 rule 3 bounds only `land wait`'s own reads, at the
   same rate.
7. Exit codes in this stage follow section 3.5's table, read per verb:

   | Verb | 0 | 1 | 2 | 3 or 4 |
   |---|---|---|---|---|
   | `land record` | read `next` | read `next` | stop `refused` | stop `failed` |
   | `land status` | read the row | read the row: 1 says some pull request needs a fix, not necessarily this one | stop `refused` | stop `failed` |
   | `land arm` | go to 1 | not an exit this verb has; stop `failed` | rule 4 | stop `failed` |
   | `land wait` | go to 1 | go to 1; rule 5 stops the loop when the wait is spent | stop `refused` | stop `failed` |

   `land record` answering `open`, `land status` and `land wait` write
   nothing, so section 3.5's progress rule does not apply to them; rule 5 is
   their bound.

Founding deferral `F-02` withholds publication from every product verb
except those its narrowings name, and `land arm` and `land open` are named
for acts an operator invokes. This spec narrows nothing and adopts no row.
It relies on an entry the founding record already holds, in
`docs/decisions/00-founding-decisions.md` section 5 under 2026-12-03, "an
operator's `loop run` is operator-invoked", which reads the calls this
driver makes as the acts of the named operator who invoked it. The
conditions written there are met as follows: each call is recorded with
that operator and the invocation (section 3.9), every condition of the two
earlier narrowings holds for it unchanged, and the driver acts only under
the committed `loop` member.

Of spec 063's four writing verbs the driver invokes `land arm` and no other.
It never calls `land push`, `land restack` or `land cancel-superseded`: each
rewrites or cancels something on the grounds of a judgement the driver does
not have.

### 3.7 The base

`run` resolves its base from the target checkout's `HEAD`, and `work list`
reads the corpus in that checkout. After a merge both are one commit behind
what the remote holds, and the ready set still offers the spec that just
landed. So an iteration begins with the **base step**, the one effect the
driver performs that is not another verb's:

1. `git fetch origin <landing.default_branch>`, with the operator's own Git
   and credentials, outside every confinement. A fetch that fails, for any
   reason Git gives, stops the loop `failed`, `fetch-failed`, exit 4, with
   Git's exit code in the detail. It is not retried, and no run is started
   on a base the driver could not compare with the remote.
2. If the local default branch already is the fetched head: nothing.
3. Otherwise the checkout is fast-forwarded to the fetched head, when all of
   these hold, and otherwise the loop stops `refused` with the reason and
   the checkout is untouched:

   | Condition | Reason |
   |---|---|
   | `landing.default_branch` is supplied. | naming the key |
   | The checkout's `HEAD` is that branch. | `checkout-not-on-default-branch` |
   | No tracked file is modified or staged. | `checkout-dirty` |
   | The fetched head descends from the local one. | `base-diverged` |

A local default branch ahead of the remote is `base-diverged` too: a run
started on it would be refused at delivery (`base-not-on-default-branch`,
spec 082 section 3.9) after its whole budget was spent.

The fast-forward never merges, rebases, stashes, resets or checks out
another branch. The project declaration, and with it `loop`, `review` and
`landing`, is read at the commit the base step leaves at `HEAD`.

### 3.8 Stops

Every invocation ends in one **stop**: a word, a reason from that word's
closed set, and the detail the verb that caused it returned.

| Stop | When | Reasons | Exit |
|---|---|---|---|
| `idle` | No admitted ready row. | none | 0 |
| `bound` | `max_runs` iterations were begun, or `--max-runs` of them. | none | 0 |
| `waiting` | A delivered pull request was still in flight when `wait_seconds` was spent. | `running`, `merging`: the last action read | 1 |
| `operator-required` | The record names a state only a person moves. | spec 082's `nextReason` words (section 3.14); `closed`; `still-ready`; `review-exception`; `land-update`, `land-retarget`, `land-stacked`, `land-draft` | 1 |
| `delivery-failed` | The delivered pull request's check or hosted review failed it. | `fix`, `hazard` | 1 |
| `halted` | A halt denies `run-admission` or `dispatch`. | the scope | 2 before any step, else 1 |
| `not-armed` | The project is not armed. | none | 2 |
| `not-configured` | Section 3.2. | the member | 2 |
| `refused` | Section 3.3, section 3.7, or a verb the driver invoked exited 2. | that verb's reason word, or the reason the section names | 2 before any step, else 1 |
| `failed` | A verb exited 3 or 4, the driver could not write its record, or `no-progress`. | the verb and its code, `record-unwritable`, `no-progress`, `fetch-failed` | 4 |

The exit codes are spec 006 section 3.3's: 2 says nothing was done, so a
stop reached after at least one step is a finding, 1, and the caller reads
the word. `--json` prints one object: `invocation`, `operator`,
`configuration` (each value with its layer, or `defaulted`), `iterations`
(the loop records this invocation closed) and `stop` (`word`, `reason`,
`detail`, and the `run` and `spec` it concerns, or null).

A stop changes nothing. The driver does not hold, cancel, close, revert or
clean up on the way out: the run is where the last verb left it, which is a
state `review show` describes.

### 3.9 The loop record

Two evidence subjects join the repository's chain (spec 003 section 3.3):

| Subject | Identity | Written |
|---|---|---|
| `loop-step` | `loop-step-NNNNNN` | An intent before each step and its outcome after it. |
| `loop` | `loop-NNNNNN` | Once, when an iteration ends or the invocation stops inside it. |

**The step intent** names the invocation, the iteration's number, the spec,
the run (or `none` before one exists), the step word of section 3.5 or 3.6
(`base` for section 3.7), the `next` word or `land status` action that
selected it, the run's version, and the verb's argument vector. The vector
is identifiers, numbers and words from closed sets, and the `<operator>`
name; nothing a session wrote is in it.

**The step outcome** repeats the intent's identity and adds the verb's exit
code, its reason word when it exited 2, and the identity and digest of the
last record about that run in the chain after the step: the record the step
produced, or the same one as before when it wrote nothing. The base step
records the head before and after in its place.

**The loop record** closes an iteration. It holds the invocation and its
operator; the spec and the report row it was picked from; the run, and
whether this invocation `started` or `continued` it; the digest and layer of
the `loop` member and the digest of the run's work order; the step records
in order; how the iteration ended, `done` or the stop with its reason; the
pull request and merge commit when the `delivery` records name them; and
`humanActs`.

`humanActs` is read from the run's records when the iteration closes, and
is the list of every record there that a person caused, each with its
identity and a kind from a closed set:

| Kind | Record |
|---|---|
| `decision` | A `review-decision` made by an operator (`review land`, `review hold`). |
| `answer` | A `question-answer` (spec 080 section 3.5). |
| `input` | An operator input (spec 053). |
| `reconciliation` | A reconciliation of spec 003 section 3.6.1. |
| `override` | A readiness override that admitted the spec (spec 003 section 3.1.4). |
| `outside-loop` | Any other record about the run that lies inside no `loop-step` bracket: a verb somebody invoked by hand. |

An iteration that ended `done` with an empty `humanActs` is the evidence
that a pull request was produced, decided, delivered and recorded with no
local human step. A non-empty list says exactly which steps a person took.

What it does not establish, named as constitution X requires: anything a
person did on GitHub. The owner approving an Environment, a push to the
delivered branch and a merge by hand are not local records. The loop record
holds what `land status` and `land record` answered, and claims no more.

An invocation that performs no step (a refusal at admission, or `idle` or
`bound` before any step) appends nothing. A record that cannot be written
stops the loop `failed` before the step it would have described.

### 3.10 Resuming

The driver keeps no state of its own. Killed at any point and started
again, an invocation:

1. Finds any `loop-step` intent with no outcome and closes it `abandoned`,
   with no exit code. It infers nothing from it: what the verb did is in
   the run record under that verb's own brackets (spec 003 section 3.3).
2. Passes admission. A step that was launching an attempt when the driver
   died left that attempt live or unresolved, which section 3.3 refuses:
   reconciling it is an operator's act (spec 003 section 3.6.1) and no
   driver's.
3. Picks as section 3.4 picks, which finds the unended run and reads its
   `next`.

No step is done twice, because each is selected by a state its own effect
ends:

| Step | Why a second invocation does not repeat it |
|---|---|
| `run` | The spec then has an unended run, and section 3.4 continues it. |
| `accept`, `decide` | The acceptance or decision record moves `next`. |
| `judge` | A slot with a verdict is never run again (spec 082 section 3.3). |
| `rework` | The new attempt is the latest; its `next` is `accept` or `operator`. |
| `deliver` | `land open` resumes its three effects and answers `already-delivered` (spec 082 section 3.9). |
| `land arm` | `already-armed`, exit 0, before any write (spec 063 section 3.3). |
| `land record` | Appends once (spec 082 section 3.10). |
| `base` | A fast-forward to the head already held is nothing. |

A person may perform any step by hand between invocations: decide, answer,
reconcile, start a new run. The next invocation continues from what the
record then says, and the act appears in `humanActs`.

### 3.11 What the driver never does

Each of these is some verb's to do on an operator's word, or nobody's, and
the driver has no path to it:

- arm or disarm a project, or register one;
- answer a question, send an operator input, or reconcile an attempt;
- record `review land` or `review hold`, or grant an override or an
  approval;
- approve an Environment, merge, enable auto-merge on a head `land arm`
  refuses, bypass or reorder a merge queue, re-run a job or cancel a run;
- push anything itself, force-push, close a pull request or delete a branch;
- lift a halt, raise `max_attempts`, `max_runs` or any other bound, or
  change a work order member of a run that exists;
- invoke a writing verb again when the run's version and `next` have not
  moved (section 3.5 rule 2).

### 3.12 A failed pull request

When CI or the hosted AI review fails the delivered pull request, the
driver stops `delivery-failed`. It does not rework, because specs 082 and
063 together give it no verb that can, and it may not add one:

1. **No hold after delivery.** `run --rework` requires a `hold` decision in
   force that carries a finding (spec 082 section 3.8). Once delivery has
   begun every decision verb refuses `delivered` (section 3.6 there), so the
   decision in force for a delivered candidate is `land` and stays `land`.
2. **No finding to carry.** A rework carries a judge's findings or an
   operator's reason. The hosted review's findings (spec 062's `record`) and
   a failed check's name are in no local record, and no verb reads them into
   one. Turning them into a hold is a decision, which is exactly what the
   driver must not make.
3. **No delivery to the same pull request.** `land open` pushes
   `statecraft/<run-id>/<attempt>` with the run's base as the commit's
   parent, without force, one pull request per candidate (spec 082 section
   3.9). A rework is a new attempt and a new candidate: its delivery is a
   new branch and a second pull request, and nothing closes the first.
4. **`land push` is not that verb.** It pushes a worktree's checked-out head
   branch with a lease and runs `landing.pre_push` first (spec 063 section
   3.4). A delivered commit has no worktree, and spec 082 section 3.9
   declines `pre_push` for candidate content on purpose.

So the missing piece is spec 082's to gain by amendment, in three parts: a
record of the outer gate's result for a delivered head, a decision source
that may hold on it, and a `land open` that delivers attempt *n+1* as a
commit on the delivered branch whose parent is the delivered commit, which
needs no force. None of it is sequencing. When `review show` answers
`rework` for such a run, section 3.5 already follows it; the one row of this
spec that changes is section 3.6's `fix`.

Until then a person reads the failure and chooses: fix and push to the
branch by hand, close the pull request and start a new run, or amend the
spec.

### 3.13 Exit codes

| Verb | 0 | 1 | 2 | 4 |
|---|---|---|---|---|
| `loop run` | `idle`, `bound` | `waiting`, `operator-required`, `delivery-failed`; `halted` or `refused` after a step | `not-armed`, `not-configured`; `halted` or `refused` before any step | `failed` |
| `loop show` | the fold | | the target is not registered | an unreadable chain |

3 is usage, as spec 006 section 3.3 fixes.

### 3.14 The amended specs

- **Spec 002 section 3.16**: the project block carries a fourth member
  another spec reads, `loop` (section 3.2), supplied by the committed
  project layer only.
- **Spec 003 section 3.2**: "the operator's checkout is never edited" gains
  one exception, the fast-forward of section 3.7 on its four conditions. No
  session, check or commit runs in the checkout, as before.
- **Spec 006 section 3.1**: the two verbs of section 3.1. Its sentence that
  no `work` verb schedules stands: `work list` still only reads, and `loop
  run` is where the first ready spec is taken. **Section 3.12**: "no
  automatic retry" stands, since the driver invokes `run --rework` on a
  recorded hold and never a retry. **Section 4**: the scheduling policy is
  no longer only "the operator names a unit of work"; it is also "the first
  admitted ready row", and nothing further.
- **Spec 050 section 3.2**: the `dispatch` scope has a dispatcher to stop.
  A halt of `dispatch` refuses `loop run` and stops a running loop before
  its next step; it does not cancel the step in flight, which is what
  halting `run-admission` or `tool-effects` does.
- **Spec 082 section 3.11**: `next` is `operator` in four more states its
  table does not place: the latest attempt ended other than `completed`,
  the latest attempt has no outcome and is not live, the acceptance in
  force records an authority change, and the acceptance in force is
  otherwise not `accepted`. `review show --json` gains `nextReason`, present
  when `next` is `operator`, one word from a closed set:

  | `nextReason` | State |
  |---|---|
  | `mode-operator` | Every slot returned and `decision.mode` is `operator`. |
  | `hold-not-reworkable` | Held, and the decision carries no finding. |
  | `rework-bound` | Held with findings, at the attempt bound. |
  | `attempt-not-completed` | The latest attempt ended `failed`, `refused`, `interrupted` or `cancelled`. |
  | `attempt-unresolved` | The latest attempt has an intent and no outcome. |
  | `authority-change` | The acceptance in force records that the candidate touches the authority set (spec 005 section 3.3): a declaration, a hook, a check, or a spec's `implementation`, `status`, `establishes`, `extends`, `amends` or `depends_on`. |
  | `not-accepted` | The acceptance in force reads anything but `accepted`, for any other cause. |

  **Section 4**: the loop driver is this spec.

No acceptance command of the amended specs is replaced, so this spec
declares no `amends_verification`.

### 3.15 Observable negative cases

| Case | Required behavior |
|---|---|
| `loop run` on a registered project that is not armed | Exit 2, `not-armed`; nothing appended, nothing started. |
| The base's declaration has no `loop` member | Exit 2, `not-configured`; no default work order is used. |
| `loop` has `max_runs` and no `work_order` | Exit 2, `not-configured`, naming `work_order`. |
| `--max-runs 9` with `max_runs` 5 | Exit 2, `refused`, naming the constraint and its layer. |
| A second `loop run` while one runs | Exit 2, `refused`, `loop-held`. |
| `loop run` with `STATECRAFT_RUN_ID` set | Exit 2, `refused`, `inside-run-attempt`. |
| The ready set holds only a `draft` the policy excludes | Exit 0, `idle`. |
| Two specs are ready and the first one's run is `next: operator` | Stop `operator-required`; the second spec is not started. |
| `halt` of `dispatch` during an attempt | The attempt runs to its outcome; the loop stops `halted` before `accept`. |
| A run's attempt ends `refused` | Stop `operator-required`, `attempt-not-completed`; no retry. |
| A question expires unanswered | The attempt ends `interrupted`; stop `operator-required`, `attempt-not-completed`, the detail naming `question-expired`. |
| A completed attempt changed nothing | `accept` exits 1, `not-attempted`; stop `operator-required`, `not-accepted`. |
| The pull request merged under `completion: delivery` | The fast-forwarded base holds the spec `complete`; `work list` no longer offers it; the next row is taken. |
| A candidate adds an `extends` edge to its spec, or edits `.statecraft/environment.json` | `accept` records the authority change; stop `operator-required`, `authority-change`; no judge, no decision, no second `accept`, no rework. |
| `accept` reports a failed suite | Exit 1 from the step; stop `operator-required`, `not-accepted`; `accept` is not run again by a later invocation. |
| `review decide` under mode `operator` | Never invoked: `next` is `operator`; stop `operator-required`, `mode-operator`. |
| A policy hold for `authority-change` | Stop `operator-required`, `hold-not-reworkable`, the detail naming the condition. |
| A hold with findings on a run with three attempts | Stop `operator-required`, `rework-bound`; `run --rework` is not invoked. |
| A verb returns 1 and neither the run's version nor `next` moved | Stop `failed`, `no-progress`, exit 4. |
| The hosted review of the delivered head reports findings and no exception is waiting | Stop `delivery-failed`, `fix`; no rework, nothing pushed. |
| The same, with a run waiting on the `statecraft-review-exception` Environment | Stop `operator-required`, `review-exception`; nothing approved. |
| A required check fails after the pull request was armed | Stop `delivery-failed`, with the action `land status` reports for it. |
| The pull request is still queued when `wait_seconds` is spent | Stop `waiting`, exit 1; the next invocation resumes at `land record`. |
| The pull request was closed unmerged | `land record` records `closed`; stop `operator-required`, `closed`; no new run. |
| The pull request merged without a completion commit and the spec is still offered after the fast-forward | Stop `operator-required`, `still-ready`; no second run. |
| `git fetch` cannot reach `origin` | Stop `failed`, `fetch-failed`, exit 4; no run started. |
| `land record` exits 2, `not-delivered`, in the land stage | Stop `refused`, carrying the reason. |
| The checkout is on a feature branch | Stop `refused`, `checkout-not-on-default-branch`; the checkout is untouched. |
| The driver is killed during `land open`'s push | The next invocation closes the step `abandoned`, invokes `land open`, which resumes; one pull request. |
| The driver is killed while an attempt is live | The next invocation is refused `live-attempt` until an operator reconciles it. |
| An operator runs `review land` on a held run, then `loop run` | The loop continues at `deliver`; the iteration's `humanActs` names the decision. |

### 3.16 How this is built

Two implementing pull requests of about 1,000 lines, each passing alone,
after specs 080 and 082 are implemented:

1. `crates/statecraft-loop/` with the step table, the stop vocabulary and
   the driver over a step trait, tested against a scripted trait with no
   process; the `loop` member; the two record subjects and their fold;
   `nextReason`; `loop show`.
2. `loop run`: admission, the loop lock, the base step, the steps bound to
   the verbs' entry points, the land stage, and the end-to-end tests.

## 4. Out of scope

- **Parallel lanes.** One spec at a time, because one attempt is live per
  repository (spec 003 section 3.7) and `F-10` stands. When lanes exist the
  pick takes more than one row and must consume spec-spine's collision
  report to do it, the loop lock and the live-attempt check become per
  lane, the base step needs a checkout per lane, and the loop record names
  the lane. That is a spec of its own, and this driver is the
  single-repository loop `F-10` waits for, not the end of that deferral.
- **A daemon, a schedule or a watcher.** `loop run` is a process that ends.
  An operator, cron or a later supervisor invokes it; `waiting` and the
  exit codes are what such a caller reads.
- **The hub and the phone.** A stop is reported on standard output and in
  the record. Nothing is notified, and spec 053 section 3.5's rule that
  nothing remote is accepted applies to every act a stop asks for.
- **Cross-repository ordering.** One registered repository per invocation.
  That the platform's spec needs a release of this one is nobody's to know
  here.
- **Choosing which specs to write, and ratifying them.** The driver builds
  what the corpus offers and the lifecycle policy admits.
- **Marking a spec complete.** Spec 085's: `land open` does it under a
  committed policy, and otherwise a person does. The driver has no step for
  it.
- **Committing the candidate.** Spec 084's: the supervisor builds the
  candidate when an attempt completes, inside `run`. The step table has no
  commit step and needs none.
- **Reworking a failed pull request** (section 3.12).
- **A cost budget.** The bounds here are counts and seconds. A verdict
  records a cost only when the provider reports one, and a bound on
  spending needs a number that is always there.
- **Retrying an attempt that did not complete.** Spec 048's operations stay
  an operator's.

## 5. Resolved decisions

**2026-12-03: the driver follows two closed vocabularies and owns none.**
`review show`'s `next` and `land status`'s action were each written so that
a caller would not have to re-derive a state. A driver that read the
records itself would hold a second copy of spec 082's fold and of spec 063's
classification, and the two copies would drift. Where a state had no word
(a failed acceptance, an attempt that did not complete) the word is added
to the verb that owns the fold, in section 3.14, and not worked out here.

**2026-12-03: a blocked spec stops the loop.** Skipping to the next ready
spec looks like progress and is a scheduling judgement: it assumes the two
do not collide, and it leaves the blocked one to age behind work that may
depend on the same files. One stop that names the spec costs a person one
decision.

**2026-12-03: the base is fast-forwarded, and nothing else touches the
checkout.** The alternatives were to stop after every merge until a person
pulls, which makes the keystroke the loop's bound, or to run from a
remote-tracking ref, which leaves `work list` reading a corpus one merge
old and offering the spec that just landed. A fast-forward of a clean
default branch is the one change to a checkout that loses nothing.

**2026-12-03: `land` and `record` are entered through `land record`.**
`review show` never reads GitHub, so it cannot know a delivered pull
request has ended. `land record` is the verb that reads it, appends once
and answers `open` without writing, which makes it safe as the first step
of both.

**2026-12-03: no rework after delivery here.** Section 3.12 lists what is
missing. Each part is a record or a decision, so each belongs to the spec
that owns records and decisions, and a driver that improvised one would be
the judgement this spec exists to keep out.

**2026-12-03: the bound is required and the driver is not a daemon.** A
loop with no committed bound spends provider usage until something else
stops it. Requiring `max_runs` makes the size of one unattended stretch a
value the project's owner committed, and ending the process makes the
schedule somebody's visible choice.

**2026-12-03: implementation, the crate before its dependencies, and
smaller changes than section 3.16 plans.** The implementation arrives in
dependency order. Its first change creates `crates/statecraft-loop/` holding
no code and no dependency, because spec 044's policy-isolation guard classes
a new crate's manifest as policy when it names a registry package, and an
existing crate's manifest as policy when a dependency line in it changes. The
dependency lines follow, and then the code in changes of about 1,000 lines
each: the tables, stops and record shapes; the `loop` member; the driver; the
records' fold; the bindings. Section 3.16's two changes would each have been
about 3,000 lines with their tests. This entry records an order; it changes
nothing the sections above require.

**2026-12-03: the member's reader checks shape and range, and `run` checks
the rest.** Section 3.2 says `run` validates the flags built from
`work_order` as it validates an operator's. So the reader in the environment
crate refuses an absent, unknown, mistyped or out-of-range entry by its
dotted name, and does not ask whether an adapter is ratified or a check name
is defined: a second copy of those rules would drift from `run`'s. A name is
lowercase letters, digits and hyphens, the form spec 082 section 3.2 gives a
check name. The member's digest, which the loop record repeats, is SHA-256
over the member's JSON with its keys sorted.

**2026-12-03: implementation, the dependency lines.** The loop crate depends
on `serde`, and on `serde_json` for its tests, at the versions every other
crate here already names, and on no crate of this workspace. `statecraft-run`
depends on it for the shape of the loop records, and `statecraft-cli` for the
driver. No registry package joins or moves in the lockfile. The four files
are named, quoted, in a comment of the front matter, as spec 082's are: spec
044's guard reads the front matter as text (spec 072 section 3.2) and admits
a manifest change beside the spec that quotes its path. The implementation
changes no other dependency line beside code.

**2026-12-03: implementation, the tables, the stops and the record shapes.**
The loop crate gains what the driver reads and writes, before the driver:
`table` (the `next` words of spec 082 section 3.11, the actions of
`land status`, and the two tables of sections 3.5 and 3.6), `stop` (the stop
words and the exit code each gives) and `record` (the shape of the two loop
records). Each vocabulary is a closed enum spelled in kebab-case, and a word
outside it parses as nothing, which the driver will stop `failed` on. "Any
step" for the exit code of `halted` and `refused` means a step that exited 0
or 1. The driver's tests named in the verification block need the driver and
arrive with it; until then `tests/vocabulary.rs` holds the spelling of every
word, both tables row by row and every stop word's exit code.

**2026-12-03: implementation, the driver over a world.** The sequencing of
sections 3.4 to 3.8 is one library operation, `drive`, over a `World` trait
that performs a step: it reads the halt state, the delivered runs and the
ready rows, reads `review show` and the delivered pull request, opens and
closes a step record around each verb it invokes, and closes the iteration.
The driver holds no rule of its own about a candidate, a verdict, a decision
or a pull request. Admission (section 3.3) is the caller's and is checked
before `drive` is entered; the halt state alone is folded again before every
step. The tests of the verification block script a world and assert the
verbs invoked and the stop reached: `step_table` holds the two tables and
the paths that end merged and recorded, `stops` one case for each stop word
and reason. `loop run`, which supplies the world that calls the real verbs,
is a later change.

**2026-12-03: implementation, the loop records in the chain.** The run crate
appends and folds the two subjects of section 3.9, `loop-step` and `loop`,
in the shapes the loop crate defines. Both are evidence records, which no
earlier fold reads, so a run's version and its last record are unchanged by
them. A step left open by an invocation that ended is closed once, as
abandoned, with no exit code. A decision is counted as a person's act unless
its record names the policy as the decider (`by.kind` of spec 082's
`review-decision` record), so a shape this build does not read is reported
as a person's and never passed over; a record about the run that lies inside
no step's bracket is reported as made outside the loop.

**2026-12-03: implementation, loop show.** `loop show` groups the run
crate's fold by invocation, in the order of each invocation's first step,
then by iteration number, then steps in chain order. It reports only what the
records hold. An iteration a `loop` record names is `closed`, with that
record's ending; one no record names is `open`, which is what a killed
invocation leaves and also what one still running shows, and the verb does
not tell the two apart. A step is `closed` with its exit code, `abandoned`, or
`open`. No stop word is reported for an invocation as a whole: a `bound` or
`idle` reached after a `done` iteration appends nothing (section 3.9), so the
record cannot say it. The operator is the one the invocation's closing
records name, and none when it closed no iteration, because a step intent
does not carry the name.

**2026-12-04: implementation, `loop run`'s world.** Each step calls the
library operation its verb's binding calls (`run_ordered`, `run_rework`,
`accept`, `judging::run`, `decide`, `delivery::open` and `record`, and the
land crate's `status`, `arm` and `wait`), with the operands read back from
the argument vector the intent names; the land verbs, which read the
working directory, are given the target's root. The loop records are
appended under the repository lock, as every other writer's. The delivered
head is the commit the `push` effect records, since no delivery here makes a
completion commit (spec 085). A run with no attempt, such as the `none` the
loop's own records name, is no run to pick or continue.

**2026-12-04: implementation, admission and the base.** Admission keeps
section 3.3's order. An unregistered target is `not-armed`, its detail
saying so; a halt state or chain that does not read is `refused`,
`halt-state-unreadable`; a `--max-runs` above the member is `refused`,
`loop.max_runs`, naming the member's layer, `project-requirement` (the flag's
is `run-choice`), and `--max-runs 0` is usage. Live and unresolved are one
test, an attempt whose intent has no outcome. Abandoned steps are closed
after admission passes, under the loop lock, so a refused invocation appends
nothing. The invocation is named `loop-<unix seconds>-<pid>`. The base step
reads the fetched head from `FETCH_HEAD`, refuses `base-diverged` when the
local branch does not resolve, and fast-forwards with `read-tree -m -u` and
an `update-ref` that names the old head. When it moves `HEAD`, the member is
read again there; absent, malformed or with another digest, the loop stops
`not-configured` naming it, and the next invocation is admitted under the
new one. `idle` after the base step leaves that step's bracket in the record;
section 3.9's "appends nothing" is read as no `loop` record.

**2026-12-04: implementation, the land stage end to end.** The scripted
`gh` spec 063's and spec 082's tests share answers `land status`, `land
arm` and `land wait` from the one state of the delivered pull request, and
`land.rs`'s own script reads the same dispatch. `loop run` is then tested
arming the delivered head, waiting on a merging pull request until it
lands, stopping `waiting` when `wait_seconds` is spent and resuming at
`land record`, `review-exception`, `delivery-failed` on `fix` and `hazard`,
each `land-<action>`, and a halt of `dispatch` raised while `land status`
reads. A land-stage stop now carries the detail `land status` gave for the
pull request, as section 3.8 has every stop carry its verb's; the driver
had dropped it. `implementation` stays `pending`: the Verification section
has the implementing change record a live run, and none is recorded yet.

**2026-12-06: `implementation` stays `pending` until the live conditions
are met.** Verification's four live-run conditions are the completion bar,
and a partial live run does not lower it: the move to `complete` waits on a
`loop run` that carries a pull request from `land open` through the hosted
review, the required checks and the merge queue to a `land record` that
reads `merged`, and on one that stops at `approve`.

**2026-12-17: an unreadable candidate reference is not a stale one.**
`review show` reads the acceptance in force as stale only when the
candidate's reference is absent or names another commit. A reference that
exists and cannot be read (an untrusted `PATH`, a file that is no object
identity) says nothing about the candidate, and answering it `accept` would
send a driver to accept again. The verb refuses instead, exit 2,
`candidate-unreadable`, its detail naming the reference and the error, and
writes nothing.

**2026-12-23 (implementation): `loop show` says whether a stop is settled.**
An iteration's `settled` holds `state` (`open`, `settled`, or `unknown` when
the chain does not read as the publisher reads it) and `by`, the record that
settled it. The answer is the inbox publisher's own fold (spec 129 section
3.3, `loop-stopped`), so the phone and the desk cannot differ, and no reader
repeats those rules. It is null for an ending that raises no item, and for a
second stop of one invocation. Nothing else in the answer changes.

## Verification

Pending implementation. Each line is one command, and each names a test the
implementing change adds.

The tests use the fake provider the run tests use, a local bare repository
as `origin`, and the scripted `gh` on `PATH` that spec 063's tests use for
every read and write of GitHub. That proves the sequencing, every stop, the
records and resumption. Four things only a live run proves, and the
implementing change records one: that a real provider session produces a
candidate the judges and the policy land; that the hosted review, the
required checks and the merge queue move a pull request `land open` made
through the actions section 3.6 expects; that the waits hold over real
durations and rate limits; and that the owner's review-exception appears as
`approve`.

```verify:cli
cargo test -p statecraft-loop --locked --test step_table
cargo test -p statecraft-loop --locked --test stops
cargo test -p statecraft-environment --locked --test negative_cases loop_member_
cargo test -p statecraft-run --locked --test loop_record
cargo test -p statecraft-cli --locked --test loop_run admission_
cargo test -p statecraft-cli --locked --test loop_run iteration_
cargo test -p statecraft-cli --locked --test loop_run stop_
cargo test -p statecraft-cli --locked --test loop_run resume_
cargo test -p statecraft-cli --locked --test loop_run base_
```
