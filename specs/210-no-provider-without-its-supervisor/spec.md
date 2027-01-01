---
id: "210-no-provider-without-its-supervisor"
title: "A provider whose supervisor is gone is stopped, its calls are refused, and reconciling asks for it first"
status: approved
implementation: in-progress
created: "2026-12-30"
summary: >
  Amends specs 003, 004 and 015. A supervisor that is killed or crashes can
  handle nothing, so its provider goes on without a deadline, a halt or a
  record, and the admission gate goes on admitting its calls. A watcher outside
  the confinement ends the provider's group when the supervisor's pipe closes,
  the gate refuses a call when no supervisor has been seen for a bounded time,
  and run reconcile refuses while the recorded provider may still run.
amends:
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "015-managed-session-evidence"
extends:
  # A provider's identity, and the watcher that ends its group.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # The refusals of a reconciliation.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The launch record's identity, and the gate's question for a supervisor.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The verbs over these.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "015-managed-session-evidence"
  - "050-local-halt"
  - "080-work-order-and-questions"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Before a provider is given its prompt, a watcher that the supervisor started outside the confinement holds the read end of a pipe whose write end only the supervisor holds; when the pipe closes without the supervisor's word that the group has ended, the watcher ends the provider's process group and exits, and signals nothing when it cannot tell that the group is the provider's."
    anchor: "3-1-the-watcher"
  - id: "R-2"
    kind: requirement
    text: "A watcher that cannot be started refuses the launch before the provider is given its prompt."
    anchor: "3-1-the-watcher"
  - id: "R-3"
    kind: requirement
    text: "The admission gate admits a call only when the supervisor's sign in the exchange directory is fresh, or its count changes within the bounded wait; with neither it refuses the call, in every mode, and logs that no supervisor was seen."
    anchor: "3-2-the-gate"
  - id: "R-4"
    kind: requirement
    text: "run reconcile refuses while the process the launch records name still runs, by its recorded identity, or while the records cannot tell, writes nothing, and names the process and how to end it; where the records cannot tell, an operator who has checked says so in the same command, and the record keeps that."
    anchor: "3-3-reconciling"
  - id: "I-1"
    kind: invariant
    text: "Neither the watcher nor the gate writes a run record or decides an outcome: an attempt whose supervisor was killed stays live until an operator reconciles it."
    anchor: "3-4-what-stays"
  - id: "I-2"
    kind: invariant
    text: "The gate's longest total wait is shorter than the time limit its hook is registered with, in every mode."
    anchor: "3-2-the-gate"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.5's table gives the result that row names, with a stand-in provider."
    anchor: "3-5-scenarios"
    inputs:
      - "crates/statecraft-adapter/src/supervisor.rs"
      - "crates/statecraft-home/src/launch.rs"
      - "crates/statecraft-run/src/recovery.rs"
---

# 210: No provider without its supervisor

## 1. Purpose

Spec 004 decided on 2026-09-16 that no provider process may outlive its attempt.
A supervisor asked to end by a signal it can handle meets that (spec 004
section 5, 2026-12-30). One that is killed, or crashes, cannot: spec 003
section 3.6.1 names the provider it leaves as a residual.

What such a provider can still do was measured with a stand-in on macOS,
2026-12-30. It has lost its model route, which lived in the supervisor, so it
gets no new reply. It can finish the calls of the last one: in `worktree` mode
the gate admitted every call it made, because the gate reads the startup
decision and never asks whether a supervisor lives. No deadline, spend limit or
halt reaches it. And `run reconcile` resolved the attempt while it ran, after
which a new `run` worked beside it.

## 2. Territory

The supervisor in `crates/statecraft-adapter/`, the gate and launch in
`crates/statecraft-home/`, reconciliation in `crates/statecraft-run/`, and their
verbs in `crates/statecraft-cli/`. No unit is claimed. The change that builds
this adds the `extends` edges it needs.

## 3. Behavior

### 3.1 The watcher

The supervisor starts one more process for each provider: this product's own
binary, outside the confinement, in a process group of its own, holding the read
end of a pipe. Only the supervisor holds the write end. It is close-on-exec, so
no provider or tool inherits it. When the supervisor has seen the group end, it
writes one byte and the watcher exits. When the pipe closes with no byte, the
supervisor is gone, however it went, and the watcher ends the group as the
supervisor does at a deadline.

It is started before the provider is given its prompt, and answers with the
version of what it and the supervisor say to each other. A launch that cannot
start it, or gets another version because the binary was replaced in between, is
refused. It reads no record, no credential and no stream.

**Whose group it is.** A process id can be used again. When the provider is
spawned the supervisor reads its identity: the id, the start time the system
gives that process, and the system's own boot identity. It passes this to the
watcher and writes it to `launched.json`. While the supervisor lives it has not
reaped the provider, so the id cannot be another's. Once the pipe has closed the
watcher reads the identity again, before each signal. It signals the group only
when the process with that id has the recorded start time. When that process is
gone, or its start time differs or cannot be read, the watcher signals nothing:
the id may be another's by then. Descendants the provider left in that moment
are a residual, and section 3.2 refuses their calls.

A watcher that is itself killed leaves section 3.2 alone to act.

### 3.2 The gate

The supervisor keeps a sign in the attempt's exchange directory, which the child
can read and not write: a file holding a count and the time, replaced at least
every two seconds with the count one higher. The gate reads it once for each
call: after the startup decision, or, in an attempt that asks, after the answer,
because a question no supervisor answers is refused already.

A supervisor is seen when either holds:

- the sign's time is not later than now and at most 10 seconds earlier; or
- the sign's count changes while the gate watches, for up to 10 seconds.

The second decides whenever the clock cannot. A sign from the future, or one the
clock has jumped past, is not fresh, and a living supervisor changes it within
two seconds. A dead one's sign never changes. A clock set back into its window
makes it fresh for at most those 10 seconds of clock time. A machine that slept
is not refused at once, for the same reason.

With neither, the gate refuses with the blocking code and logs
`withheld: no supervisor`.

**A supervisor that is stopped and not dead** (Control+Z, a debugger) is not
seen either, and its calls are refused after the wait. That is intended: it
keeps no deadline and reads no halt. The pipe stays open, so the watcher does
nothing. When it goes on, the sign changes and later calls are admitted. The
refused ones are not repeated by this product.

**The time limit.** A hook the provider ends at its limit may let the call
proceed (spec 099), so the gate must answer first. Its longest total is 40
seconds in an attempt that asks nothing: 30 for the decision and 10 for the
sign, against a limit of 60. In one that asks it is the question's expiry plus
70: 30 for the decision, the expiry and its margin of 30, and 10 for the sign,
against a limit of the expiry plus 90. A test compares the two from the constants
themselves. A gate the provider ends by a signal it can handle still leaves with
the blocking code, as today.

**An attempt of another release.** The gate is written for each attempt by the
supervisor that launches it, so the two are always of one release, and replacing
the binary during a run changes neither. An attempt an older release launched
keeps that release's gate, which asks for no sign, and is not cut.

This replaces, for spec 015 section 3.32 rule 26, "admits when the decision is
`admitted`" by "admits when the decision is `admitted` and a supervisor is
seen". It does not reach a command already running; section 3.1 does.

### 3.3 Reconciling

Spec 003 section 3.6.1 rule 2 has `run reconcile` record whether a process with
the recorded id exists, and stop nothing. It now compares the identity of section
3.1 before it writes:

| The process with the recorded id | `run reconcile` |
|---|---|
| None, and no process in its group | Goes on, as today |
| Has another start time, or the system has started again since | Goes on, and records that the id is another process's |
| Has the recorded start time | Refuses, `provider-running` |
| Cannot be told: the record holds no start time (an older release), it cannot be read, or only the group remains | Refuses, `provider-may-run` |

A refusal exits 2, writes nothing, and names the process id, when it was
confirmed, and the command that ends its group. For `provider-may-run` alone, an
operator who has looked and found another process gives `--not-the-provider`, and
the reconciliation records that they did. Reconciling still ends nothing itself.

### 3.4 What stays

An attempt whose supervisor was killed stays live, its launch state
`outcome-unknown`, until an operator reconciles it. The watcher writes nothing,
because a record needs the chain's lock and its reader. Descendants that left the
process group stay spec 004's bound.

### 3.5 Scenarios

| Case | Required result |
|---|---|
| The supervisor is killed while its provider works | The group is gone within 5 seconds; the attempt is live |
| The provider ends by itself, or is stopped | The watcher exits; nothing is signalled after it |
| The watcher cannot be started | Refused; the provider got no prompt |
| The binary is replaced between the supervisor's start and the watcher's | Refused; the provider got no prompt |
| The provider ended and its id is another process's when the pipe closes | Nothing is signalled |
| The start time cannot be read when the pipe closes | Nothing is signalled |
| Supervisor and watcher are both killed; a call follows | The gate refuses it in `worktree` and in `ask` mode |
| The supervisor is stopped, and later goes on | Calls are refused after the wait; later calls are admitted |
| The sign is old and its count changes within the wait | The call is admitted |
| The sign is from the future, the supervisor alive | Admitted once the count changes |
| The sign is from the future, the supervisor dead | Refused after the wait |
| The clock is set back over a dead supervisor's sign | Refused once the clock is 10 seconds past the sign |
| A call takes the longest wait of its mode | The gate answers before its hook's limit |
| The binary is replaced during a run | The attempt goes on with its own gate and watcher |
| The child tries to write the sign | Refused by the confinement |
| `run reconcile` while the recorded process runs | Refused, `provider-running`; nothing written, with or without the flag |
| The id is another process's, by its start time | Goes on, and the record says so |
| The record holds no start time and the id exists | Refused, `provider-may-run`; with `--not-the-provider`, recorded with what the operator said |
| `run reconcile` after the provider and its group ended | As today |

## 4. Out of scope

- Signals the supervisor can handle: spec 004 section 5.
- Resuming a provider, or adopting one that was left.
- Provider processes that no attempt holds: judges and captures.

## 5. Resolved decisions

**2026-12-31 (owner's decision): both the watcher and the gate.** After a
forced kill or a crash the leftover provider is stopped, and its calls are
refused. The watcher ends a running command and the process; the gate still
refuses calls when the watcher was killed too. The gate alone would have been
smaller and would have left the process.

**2026-12-31 (owner's decision): `run reconcile` refuses.** It refuses while the
process may still run, with section 3.3's flag as the way past where the records
cannot tell. A warning is what it gives today, and a new run then worked beside
the old provider.

**2026-12-31 (owner's decision): approved, with what the draft added.** Three
parts were not in the two questions above: a launch whose watcher cannot be
started is refused (R-2); a supervisor that is stopped, as Control+Z does, is not
seen, so its provider's calls are refused until it goes on (section 3.2); and
`--not-the-provider` lets an operator who has looked reconcile where the records
cannot tell (section 3.3). The owner approved this spec with them.

**2026-12-31: how the build reads section 3.3.** It is built in two changes,
this section's first. A provider that ended and is not reaped yet counts as
ended, so only its group can still be in doubt. An identity is the start and the
boot as the system writes them, compared and never read as a time. A refusal
leaves a halt request that waits (spec 050) unapplied too, for it writes nothing.
The record says `notTheProvider` only where the flag answered a doubt: given
where nothing was in doubt, it is accepted and not recorded. A refusal carries
its word as `reason`, and `pid`, `confirmedAt` and `command`, beside `refused`.

**2026-12-31: how the build reads sections 3.1 and 3.2.** The watcher is started
right after the spawn confirmation is on disk, and its answer is waited for up to
10 seconds. Where the system does not say when the provider started, no watcher
could ever act, so the launch is refused as for one that cannot be started. A
provider that has ended by then needs none: no watcher signals for an ended
leader. The supervisor learns this by a wait on its own child that does not reap
it, never from an absent id. Supervision then goes on as for any other provider
that ends: it records how, and ends or names what is left in the group. The
sign is replaced every second on a thread of its own, so a supervisor that waits
for something else is still seen. Whether the sign is fresh is asked once: asked
again, a sign from the future would become fresh while nobody replaces it. In an
attempt that asks, the supervisor is looked for before the answer is recorded as
delivered. The watcher signals by the system call, so no `kill` program has to be
there. The supervisor reaps its watcher however supervision ends, and kills one
that has not exited after 7 seconds. The sign is removed when supervision ends.

**2026-12-31: a stopped supervisor is tested as one run.** It is stopped with
SIGSTOP and goes on: the call made meanwhile is refused after the wait, the
watcher ends nothing, and the run then completes. Two rows have no test, for a
test cannot set the clock or make the system withhold a start time.

**2026-12-31: two run tests read what they had assumed about time.** The fake
provider lists its exchange folder once it has its prompt, which it gets only
after the first sign is written. The test of a spent budget (spec 080 section
3.7) reads from the answer whether the session was admitted before the budget
ended, and doubles a budget that was too short for the start.

## Verification

Section 3.1's rows are `a_killed_supervisor_leaves_no_provider` and
`an_attempt_that_ends_leaves_no_watcher_and_no_sign` in the CLI's `run_startup`
suite, `r2_a_provider_without_a_watcher_is_refused` in its unit tests, and the
adapter crate's `watcher` module. Section 3.2's are the home crate's
`supervisor_sign` suite; that the child cannot write the sign is a case of
`run_startup`'s hostile provider. Section 3.3's rows are `a_reconciliation_asks_for_the_recorded_provider_first`
in the CLI's `run_startup` suite, and the unit tests of the adapter crate's
`identity` module.

```verify:cli
cargo test -p statecraft-adapter --locked
cargo test -p statecraft-run --locked
cargo test -p statecraft-home --locked --test supervisor_sign
cargo test -p statecraft-cli --locked --test run_startup
```
