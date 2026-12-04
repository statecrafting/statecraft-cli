---
id: "093-workspace-follows-base"
title: "A run's workspace follows the base while the run has no candidate"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 003, 082 and 084. A run's workspace is prepared once, and a
  later attempt reuses it whatever the base has become, so once the base
  advances every later attempt ends `interrupted` or `base-differs` and no
  verb releases it. While a run has no candidate in force, a new attempt that
  is not a rework now re-prepares the workspace at its own base, discarding
  the dead attempts' tree, and records the preparation, which is what
  `base-differs` and a rework then read. A run with a candidate in force is
  never re-based: its mismatch is refused before any session, naming both
  bases.
amends:
  - "003-work-and-run-semantics"
  - "082-judges-and-decision"
  - "084-the-run-commits-the-candidate"
extends:
  # The decision, the re-preparation and its record, before an attempt's intent.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: corrective }
  # The base the candidate build and a rework read, and the refusal's exit.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
depends_on:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "048-run-operations"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "084-the-run-commits-the-candidate"
  - "090-candidate-references-with-the-workspace"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Before a non-rework attempt of a run with no candidate in force, whose workspace exists and whose private branch head or prepared base is not the attempt's base, the supervisor re-prepares the workspace at the attempt's base: the worktree and its tree are removed and the private branch is set to that base; when the branch head already is that base only the preparation is recorded and nothing is touched."
    anchor: "3-2-when-the-workspace-follows-the-base"
  - id: "R-2"
    kind: requirement
    text: "A workspace that is absent while the run has a recorded attempt is prepared afresh at the attempt's base, whatever its private branch holds, and the preparation is recorded."
    anchor: "3-2-when-the-workspace-follows-the-base"
  - id: "R-3"
    kind: requirement
    text: "Each such preparation is an intent appended before the workspace is touched and an outcome after it, naming the run, the planned attempt, the action, the new base, the previous prepared base and branch head, and the attempts whose work tree it discarded; a preparation that fails appends no attempt."
    anchor: "3-3-the-preparation-record"
  - id: "R-4"
    kind: requirement
    text: "A run's prepared base is the new base of its latest successful preparation record, and otherwise its first attempt's base; the candidate build's base-differs test and a rework's base read it."
    anchor: "3-4-what-reads-the-prepared-base"
  - id: "R-5"
    kind: requirement
    text: "A non-rework attempt of a run with a candidate in force whose base is not the run's prepared base is refused, exit 2, before any record is appended and any process is created, naming both bases."
    anchor: "3-5-a-run-with-a-candidate-in-force"
  - id: "I-1"
    kind: invariant
    text: "A rework attempt, and an attempt of a run with a candidate in force, never removes, re-prepares or records a preparation of its workspace, and no preparation of this spec deletes a reference."
    anchor: "3-5-a-run-with-a-candidate-in-force"
  - id: "I-2"
    kind: invariant
    text: "A base revision that moves during an attempt still makes its outcome interrupted."
    anchor: "3-6-what-is-unchanged"
  - id: "V-1"
    kind: verification
    text: "An attempt after an advanced base with no candidate re-prepares, its session sees the new base, it is not interrupted, its candidate is committed on the new base and accept accepts it; an absent workspace is prepared and recorded; a run with a committed candidate is refused before its session naming both bases; a rework is unchanged; a base that moves during an attempt is interrupted."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/session.rs"
      - "crates/statecraft-run/src/workspace.rs"
      - "crates/statecraft-cli/src/attempt.rs"
      - "crates/statecraft-cli/src/application.rs"
---

# 093: A run's workspace follows the base while the run has no candidate

## 1. Purpose

Spec 003 section 3.2 prepares a run's workspace once and makes re-preparing
it a no-op; section 3.8 makes a base that moves during an attempt
`interrupted`, judged against the workspace's branch head; spec 084 section
3.5 reads the prepared base from the run's first attempt. None follows a
base that advanced *between* attempts: every later attempt then ends
`interrupted` or `base-differs`, and no verb re-prepares the workspace
(section 5). Spec 083's base step advances the base between invocations, so
one refused or interrupted first attempt strands its spec.

## 2. Territory

No file is claimed. The rule and its record are in `crates/statecraft-run/`
(spec 003's), where an attempt begins; the base the candidate build and a
rework read is in `crates/statecraft-cli/` (spec 006's).

## 3. Behavior

### 3.1 A candidate in force

A run has a **candidate in force** when any of its attempts:

- concluded `completed` with a `candidate` member whose state is
  `committed`, or with no `candidate` member at all (an attempt concluded
  before spec 084, or by a path that builds none: `accept` then identifies
  its candidate from the private branch, spec 084 section 3.7); or
- was reconciled `confirmed` (spec 003 section 3.6.1 rule 4: the retained
  workspace carries the confirmed effect).

Every acceptance, decision and delivery is of such an attempt (spec 084
section 3.7, spec 082 sections 3.6 and 3.9). Any other candidate state, or
an attempt that did not complete, leaves none.

### 3.2 When the workspace follows the base

When an attempt begins, after the halt and live-attempt checks and before
anything about it is appended, and when it is not a rework (spec 082
section 3.8) and its run has no candidate in force:

| The workspace | The supervisor |
|---|---|
| Absent, and the run has a recorded attempt | Prepares it afresh at the attempt's base, the private branch set to that base whatever it held. Action `prepared`. |
| Present, and its private branch head is not the attempt's base | Removes the worktree, discarding its tree, and prepares it afresh as above. Action `re-prepared`. |
| Present, its head is the attempt's base, and the run's prepared base (section 3.4) is not | Touches nothing and records the preparation. Action `recorded`. |
| Anything else | Nothing, as before. |

A run with no recorded attempt is prepared as before. A path held by
anything but a worktree is still refused, naming it, with no deletion.

**What is discarded**: the work tree of every attempt since the previous
preparation and any commit a session made on the private branch. None of
it is a candidate, and on the new base its files would undo whatever lies
between the two (spec 084 section 3.5). The record names those attempts
and the branch head they left; nothing else of them is kept.

### 3.3 The preparation record

One intent, appended and durable before the workspace is touched (spec 003
section 3.3), and one outcome after it, both in the repository's run record
under the run, attempt `0` and subject `workspace-preparation`. The intent
names the planned attempt, the action, the new base and the previous
prepared base and branch head; the outcome repeats them with `prepared`
true, the discarded attempts and the workspace path, or `prepared` false
and the error. A preparation that fails ends the begin as a workspace
refusal (exit 2) and appends no attempt; a later attempt meets the rule
again. Neither record is an attempt, so neither changes what spec 003
section 3.6.1 counts as live.

### 3.4 What reads the prepared base

A run's **prepared base** is the new base of its latest preparation record
whose outcome says `prepared`, and otherwise its first attempt's base. It
is spec 084 section 3.5's "base commit recorded by the attempt the
workspace was prepared for", which the candidate build compares, and spec
082 section 3.8's "run's recorded base", on which a rework starts. A run
never re-prepared reads what it read before.

### 3.5 A run with a candidate in force

Sections 3.2 and 3.3 never apply to a rework or to a run with a candidate
in force: the workspace is reused as before, so a rework keeps building on
its candidate and a delivered candidate is never re-based. A non-rework
attempt of such a run whose base is not the run's prepared base is refused,
exit 2, before any record is appended or any process exists, naming the
run and both bases. What the operator does next is theirs.

### 3.6 What is unchanged

Spec 003 section 3.8's row stands: a base that moves while an attempt runs
makes it `interrupted`. A re-preparation deletes no reference; only spec
090's release does. Spec 048 section 3.1's `attempt.retry`, "from a fresh
workspace at the base revision resolved now", gets that here when the run
has no candidate in force. Spec 003 section 3.2's no-op holds except as
section 3.2 here says, and its section 3.8 gains sections 3.2 and 3.5 as
rows.

## 4. Out of scope

- Carrying a dead attempt's work onto the new base.
- A verb that releases a workspace (spec 090 section 4).
- A rework whose private branch a session moved, which still ends
  `interrupted` at conclusion.
- The loop driver: an attempt that did not complete is still `next:
  operator` (spec 083 section 3.5), and a plain `run` recovers it.

## 5. Resolved decisions

**2026-12-04: the measurement.** Run `091-provider-qualify`: attempt 1 was
refused at startup admission on base `ee0408e69`, where its workspace was
prepared; the checkout then fast-forwarded to `b8d673980`. Attempt 2 was
admitted, the adapter claimed `completed`, and the supervisor decided
`interrupted` ("the base revision moved during the attempt") against the
workspace's branch head, though nothing moved during it. With the worktree
and branch removed by hand, attempt 3 got a fresh worktree at `b8d673980`,
completed, and its candidate was `base-differs` against attempt 1's base;
`accept` answered `no-candidate`. No attempt produced a candidate.

**2026-12-04: follow only while nothing is in force.** A candidate's
commit, its acceptance, a decision and a delivery all name the base they
were made on, and a rework must build on the candidate. Re-basing any of
them would change what a record says. A run with none of them has nothing
a record names in its workspace.

**2026-12-04: a confirmed reconciliation counts as in force.** Spec 003
section 3.6.1 rule 4 says the retained workspace carries the confirmed
effect; discarding it would contradict that.

**2026-12-04: record without touching a workspace already on the base.**
That is attempt 3's state: a tree made at the attempt's base, whose record
names another. Its files descend from the right commit, so removing them
buys nothing, and the record alone was wrong.

**2026-12-04: refuse rather than spend a session.** The mismatch is known
before the session starts, and the old rule spent one to report it.

**2026-12-04: implementation.** `session::begin_checked` decides after the
live-attempt check, through `follow_base`, and `record_preparation` appends
the pair around `workspace::reprepare`, which removes a present worktree,
drops the registration of a missing one, and adds it with `-B` at the
base; it deletes no reference. `session::prepared_base` folds section 3.4
and is what the candidate build and `run --rework` read. The refusal is
`SessionError::BaseDiffers`, exit 2. Spec 004 section 3.17's test of a
second attempt on a new base now ignores its fake's launch log, so its first
attempt leaves no candidate and the second runs re-prepared; with one in
force it would be refused, as section 3.5 says.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-run --locked --test workspace_follows_base
cargo test -p statecraft-cli --locked --test contract_binding workspace_follows_base_
```
