---
id: "180-host-tray"
title: "A host's tray reads the host through this binary's verbs, starts and interrupts a worker at the person's request, and never reports a running worker as stopped"
status: approved
implementation: in-progress
created: "2026-12-22"
summary: >
  Amends spec 121. A person who runs a host needs to see without a terminal whether the worker
  runs, which hub it reports to and what update waits. This spec states what a
  tray may read, may do and must show. It is a client of the verbs and their
  JSON envelopes: it reads no host file, holds no credential, confirms no act,
  applies no update, and sends no kill. Interactive panes and the question
  bridge are out of scope. host status answers the running worker's process id.
amends:
  - "121-host-mode-and-hub-login"
extends:
  # Section 3.7: the worker records its process id under its lock.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # Section 3.7: host status answers it.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "007-family-envelope"
  - "121-host-mode-and-hub-login"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The tray reaches this product only by running its binary with an argument vector and checking the spec 007 envelope before any member; a member that is missing, mistyped or unknown is shown as unknown, never guessed or filled from an earlier read."
    anchor: "3-1-a-client-of-the-verbs"
  - id: "R-2"
    kind: requirement
    text: "The tray starts host run only when the person asks and a fresh host status answers enrolled true and workerRunning no; any other answer refuses with the reason shown."
    anchor: "3-3-starting-the-worker"
  - id: "R-3"
    kind: requirement
    text: "The tray stops only a worker it started, by SIGINT to its process group and a bounded wait, and never sends SIGKILL; a worker still running after the wait is left running and shown as running with its process id until the process exits."
    anchor: "3-4-stopping-the-worker"
  - id: "R-4"
    kind: requirement
    text: "host status --json gains workerPid: the process id the running worker recorded, a number while the worker's lock is held, none when it is free, and absent with a reason when it cannot be read."
    anchor: "3-7-the-process-id-of-the-worker"
  - id: "I-1"
    kind: invariant
    text: "The tray opens no port, holds no credential, sends nothing to a hub, confirms no act, applies no update and reads no file of the host directory."
    anchor: "3-1-a-client-of-the-verbs"
  - id: "V-1"
    kind: verification
    text: "Against a stub binary, each row of section 3.6's table gives the state that row names."
    anchor: "3-6-scenarios"
    inputs:
      - "specs/121-host-mode-and-hub-login/spec.md"
  - id: "V-2"
    kind: verification
    text: "host status --json answers workerPid as the running worker's process id while the lock is held, none when the lock is free although an ended worker's id is still recorded, and absent with a reason when the lock is held and the record is empty or not a number."
    anchor: "3-7-the-process-id-of-the-worker"
    inputs:
      - "crates/statecraft-host/src/lock.rs"
      - "crates/statecraft-cli/src/host_mode.rs"
---

# 180: The host's tray

## 1. Purpose

A person who runs a host needs to see, without a terminal, whether the worker
runs, which hub it reports to, and what update waits. statecraft-host's tray
app does this today by driving the `statecraft-cli` binary (its pull requests
7, 9 and 10), under no spec here. This spec states what a tray may read, may do and
must show. Spec 176 already names a tray app among the supervisors of
`host run`.

## 2. Territory

The `host status` contract of spec 121 (section 3.7). The implementing change
edits `crates/statecraft-host/`, where the worker records its process id, and
`crates/statecraft-cli/`, where `host status` answers it, under additive
`extends` edges. This spec claims no file. The tray's code moves here
later (section 5, 2026-12-24); until then the implementation is
statecraft-host's tray.

## 3. Behavior

### 3.1 A client of the verbs

1. The tray reaches statecraft-cli only by running the binary as a child
   process with an argument vector, never through a shell and never by linking
   its crates. It reads no file of the host directory.
2. It checks the spec 007 envelope before it reads any member: version 1.x,
   tool, verb, outcome and exit code in agreement, exactly one of `report` and
   `error`.
3. A member that is missing, mistyped or of a shape the tray does not know is
   shown as unknown. It is never guessed and never filled from an earlier read.
4. The tray opens no port, holds no credential, sends nothing to a hub, and
   confirms no act.

### 3.2 What it shows

From `host status --json` (spec 121 section 5, 2026-12-19, "`host status
--json`'s members"): `enrolled`, `hub`, `person`, `hostId`, `issuerRoot`,
`workerRunning`, `lastContact`, `appliedGeneration`, `update.staged` and
`update.last`. A refusal is shown in the CLI's own words, with its reason word.
A staged update is shown as staged, with its version and release; the tray does
not approve or apply it.

When `enrolled` is false the tray shows the `host login` command to run in a
terminal. It drives neither `host login` nor `host logout`.

### 3.3 Starting the worker

The tray starts `host run --json` only when the person asks, and only after a
fresh `host status` says `enrolled` true and `workerRunning` `no`. `yes`,
`unknown` and an unreadable answer each refuse, with the reason shown. The
worker's own lock (spec 121 section 3.4 rule 1) stays the authority; this check
only avoids a start known to fail. The tray starts at most one worker, in its
own process group. While `host service status` (spec 175) says registered, it
offers no Start and no Stop, and shows the service's state and process id.

### 3.4 Stopping the worker

1. The tray stops only a worker it started, when the person asks or when the
   tray quits: SIGINT to the worker's process group, then a wait of 15 seconds.
2. It never sends SIGKILL. A kill in the middle of a write can lose the
   worker's evidence or leave a worktree half written.
3. A worker still running when the wait ends is reported and left running. The
   tray shows it as running, with its process id, until the process exits:
   also while the stop is waiting, whatever `host status` answers, and
   whatever setting the person changes meanwhile. It is never shown as stopped.
4. The end of a worker is shown with its exit code or signal, and its envelope's
   `stopped` word or error reason when it wrote one.

### 3.5 What the tray is not

It is not a login item manager: registering `host run` is spec 175's
`host service`. It is not a surface for relayed acts, a dispatcher, or an
updater.

### 3.6 Scenarios

| Given | Then |
|---|---|
| An answer that is not a spec 007 envelope | Shown as unreadable; no member shown. |
| `update.staged` with a member the tray does not know | Staged update reads unknown. |
| `workerRunning` `yes` or `unknown` | Start is refused; `host run` is not invoked. |
| Not enrolled | The login command is shown; Start is refused. |
| A worker that ends on the interrupt | Shown as ended, with its code or signal. |
| A worker that ignores the interrupt | After the wait: shown as running with its process id; the process is alive. |
| The same worker, and `host status` says `no` | Still shown as running with its process id. |

statecraft-host already has stub-binary tests for each row:
`crates/host-core/tests/host_cli_stub.rs`, the unit tests of
`crates/host-core/src/host_cli.rs` and those of `src-tauri/src/host_run.rs`.

### 3.7 The process id of the worker

`host
status --json` (spec 121) gains `workerPid`: the process id the worker recorded
when it took its lock, a number while that lock is held, `"none"` when it is
free, and `{ "absent": "unreadable" }` when it cannot be read. A tray that
starts while a worker is running then has the process to name.

The worker clears any id it finds and records its own right after it takes the
lock, before anything else. The lock decides: an id an ended worker left is
never answered while the lock is free, and an empty record under a held lock
reads `{ "absent": "unreadable" }`.

## 4. Out of scope

- Interactive panes, and the hook question bridge that answers their
  questions: decided with the panes spec. Until then statecraft-host's merged
  bridge stays as it is and nothing is added to it.
- The projects view and local notifications of statecraft-host's tray app. No
  spec covers them; naming them here is not a decision to keep them.
- Bundling, signing and login items: spec 175.

## 5. Resolved decisions

**2026-12-22 (owner's decision): the tray gets its own spec, in this
repository.** The decision places the spec. It does not place the code, and it
leaves the question bridge to the panes spec.

**2026-12-24 (owner's decision, given on spec 193 item 6): the tray's code moves
to this repository.** Section 6 item 1, (a): only what this spec covers, once
spec 175's bundle can carry it. Spec 193 section 5 says what else has to be
decided first.

**2026-12-24 (owner's decision, "2 to 4 as recommended").** Item 2: while `host
service status` says registered, the tray offers no Start or Stop and shows the
service's state and process id. Item 3: the wait after the interrupt is longer
than spec 176's bound, 15 seconds. Item 4 is (a): `host status` answers the
process id, so a restarted tray can still name the worker it left running.
Cost: `host status` gains a member, which the worker has to record.

**2026-12-25 (implementation): what section 3.7 left open.** The record is the
content of `worker.lock`: the id in decimal and a line feed, so an incomplete
record is never read as a shorter id. A worker that cannot clear or write the
record does not start. A reader tries the lock shared, so two readers never
take each other for a worker, and no reader changes the record. A starting
worker tries the lock for about 0.2 seconds before it answers
`worker-running`, so a reader is not taken for a worker either. When whether
the lock is held cannot be told, `workerRunning` is `unknown` and `workerPid`
is `{ "absent": "unreadable" }`. The answer without a host directory and the
text form of `host status` are unchanged.

## 6. Open for the owner

Nothing is open: items 1 to 4 are answered in section 5 and kept as written.

1. **Where the tray's code lives.** Answered: (a) (section 5). The owner decided where the spec lives,
   not the code.
   (a) It moves to statecraft-cli when spec 175's bundle can carry it; until
   then statecraft-host's tray is the implementation. (b) It stays in
   statecraft-host.
   Recommendation: (a). Spec 121 section 3.8 says that after graduation the
   bundle "carries the app, the worker and this binary", and a spec whose code
   is in another repository has no coupling gate.
   Consequence: spec 175 section 4 puts a tray application out of its scope.
   With (a), this spec adds it to that bundle, and claims a directory when the
   code moves.

2. **A worker registered as a service.** Under spec 175 the service manager
   restarts `host run` when it exits, so a tray that interrupts it does not
   stop it, and a tray-started worker contends with it for the lock.
   (a) When `host service status` says registered, the tray offers no Start or
   Stop, and shows the service's state and process id. (b) The tray calls
   `host service disable` and `enable`.
   Recommendation: (a). Spec 175 requires a typed confirmation at a terminal
   for `enable`, which a tray cannot give.
   Consequence: with (a) the tray reads one more verb once 175 is built; before
   that, section 3.3 stands alone.

3. **The wait after the interrupt.**
   (a) Longer than spec 176's bound, for example 15 seconds. (b) 10 seconds,
   as merged.
   Recommendation: (a), now that 176 is built with its 10-second bound. With
   equal bounds, a worker that turns forced at 10 seconds can be reported as
   still running just before it exits.
   Consequence: with (a), statecraft-host's tray lengthens its wait.

4. **The process id across a tray restart.** When the tray quits and the
   worker outlives it, the next tray sees `workerRunning` `yes` and no process
   id: `host status` reports none.
   (a) `host status --json` gains `workerPid`, a number while the lock is held
   and `"none"` otherwise. (b) Leave it.
   Recommendation: (a). Without it the person cannot find the process the tray
   told them it left running.
   Consequence: with (a), spec 121's `host status` contract gains a member, and
   the worker has to record its process id for `host status` to read.

## Verification

The tray's tests (V-1) exist today in statecraft-host against a stub binary,
and no command in this repository runs them. The change that settles section 6
item 1 names that command here. V-2's test is written by the implementing
change.

```verify:cli
cargo test -p statecraft-cli --locked --test host_worker_pid worker_pid_
```
