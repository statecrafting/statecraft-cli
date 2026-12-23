---
id: "176-host-run-stops-on-request"
title: "host run answers SIGINT and SIGTERM as a requested stop, with an envelope and an exit code a supervisor can read"
status: approved
implementation: complete
created: "2026-12-19"
summary: >
  Amends spec 121. The host worker installs no signal handler, so a stop
  asked by a terminal, launchd or systemd kills it by the signal, writes no
  --json envelope, and reads to a supervisor exactly as a crash does. This
  spec makes SIGINT and SIGTERM a requested stop: the worker takes no new
  delivery and sends no heartbeat, lets the act in flight finish within a
  bound, writes its envelope with the stop word requested and exits 0. A
  second signal, or the bound running out, is a forced stop that exits 1.
  SIGKILL stays a crash. The lock is released in every case, so host status
  reads workerRunning no afterwards, with the last stop's word beside it.
amends:
  - "121-host-mode-and-hub-login"
extends:
  # Section 2: the stop, the worker's checks and worker.json's lastStop.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # Section 2: the host run binding, its signal handler and host status.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "121-host-mode-and-hub-login"
# `obligations` is spec-spine's own frontmatter field, used by approved specs
# such as 013, 014 and 018; `make gate` lints it with --fail-on-warn.
obligations:
  - id: "R-1"
    kind: requirement
    text: "host run treats SIGINT and SIGTERM as a requested stop. After the first such signal it starts no new delivery, sends no heartbeat and makes no renewal; SIGKILL and any other signal are not handled and remain a crash."
    anchor: "3-1-the-signals"
  - id: "R-2"
    kind: requirement
    text: "On a requested stop the act in flight, if any, runs to its end, its answer is offered once on the ack route, and the worker writes its envelope with report member stopped set to requested, the signal's name in signal, and the count of answers the hub did not take in unacked; it exits 0."
    anchor: "3-2-a-requested-stop"
  - id: "R-3"
    kind: requirement
    text: "A second SIGINT or SIGTERM during a requested stop, or the stop bound of section 3.4 running out, makes the stop forced: the child in flight receives SIGTERM and is reaped, nothing more is sent to the hub, and the worker writes its envelope with stopped set to forced and exits 1."
    anchor: "3-3-a-forced-stop"
  - id: "R-4"
    kind: requirement
    text: "A requested stop ends within 10 seconds of the first signal; when it has not, it becomes forced."
    anchor: "3-4-how-long-a-stop-takes"
  - id: "R-5"
    kind: requirement
    text: "After any stop, requested, forced or a crash, the worker lock is released, so host status reads workerRunning no. worker.json records lastStop, running while a worker holds the lock and the stop word once it writes its envelope, and host status answers it beside workerRunning."
    anchor: "3-5-what-host-status-reads-afterwards"
  - id: "V-1"
    kind: verification
    text: "A built host run against a fake hub, sent SIGTERM, then SIGINT, writes stopped requested with exit 0; sent two signals while an act is held in flight, writes stopped forced with exit 1; sent SIGKILL, writes no envelope; in each case host status then reads workerRunning no, with lastStop requested, forced or running respectively, and no heartbeat reaches the fake hub after the first signal."
    anchor: "verification"
    inputs:
      - "specs/121-host-mode-and-hub-login/spec.md"
      - "specs/006-command-surface/spec.md"
      - "crates/statecraft-cli/tests/host_login.rs"
      - "crates/statecraft-host/tests/stop.rs"
---

# 176: host run stops on request

## 1. Purpose

`statecraft-cli host run` (spec 121 section 3.4) is meant to be held by a
supervisor: a terminal, a macOS login item, a systemd user unit, a tray
app. Spec 121 section 3.4 rule 5 says that in a terminal it "runs in the
foreground until interrupted", and rule 4 says what its children receive
when it exits. Neither says what the worker itself answers. Today it
installs no handler, so an interrupt kills it by the signal: no `--json`
envelope is written, and the exit status is the shell's 128 plus the signal
number, which no row of spec 006 section 3.3 covers. A supervisor cannot
tell a stop it asked for from a crash, and so cannot decide whether to
restart or to report.

This spec gives the stop an answer in spec 006's vocabulary.

## 2. Territory

The worker of spec 121 section 3.4, in `crates/statecraft-host/` and the
`host run` binding in `crates/statecraft-cli/`, both owned by spec 121.
No new verb, record or file; this spec claims no unit of its own.

## 3. Behavior

This section is written to the owner's answer to each item in section 6
(items 1 to 4).

### 3.1 The signals

`SIGINT` (a terminal's interrupt) and `SIGTERM` (what launchd and systemd
send to stop a job) are a **requested stop**. From the first one the worker
starts no new delivery, sends no heartbeat and makes no credential renewal.
A heartbeat or renewal request already on the wire is abandoned, not
retried.

`SIGKILL` cannot be caught and stays a crash. Every other signal keeps the
operating system's default (section 4).

### 3.2 A requested stop

1. The act in flight, a child verb invoked under section 3.6 of spec 121,
   runs to its end: a relayed act is a short verb, and finishing it keeps
   its records whole rather than leaving them to reconciliation.
2. Its answer is offered once on the ack route. Answers the hub does not
   take, and any answers still waiting for the next heartbeat's `acked`,
   are counted and not kept (section 6 item 3).
3. The worker writes its envelope, the shape `host run` already answers
   with, and exits:

| Member | Value |
|---|---|
| `hub` | the enrolled origin |
| `stopped` | `requested` |
| `signal` | `SIGINT` or `SIGTERM`, the first one received |
| `unacked` | the number of answers the hub did not take |

The exit code is **0**: spec 006 section 3.3's "did what was asked, and
found nothing wrong". It is told apart from the existing stops this way:

| Stop | `stopped` | Exit |
|---|---|---|
| requested (this spec) | `requested` | 0 |
| forced (section 3.3) | `forced` | 1 |
| credential gone (spec 121 section 3.2 rule 5) | `logged-out` | 0 |
| hub refused the host, renewal refused | the existing words | 2 |
| a second worker | refused `worker-running` | 2 |
| crash, including `SIGKILL` | no envelope | the signal's, outside 0 to 4 |

### 3.3 A forced stop

A second `SIGINT` or `SIGTERM` during a requested stop, or the bound of
section 3.4 running out, makes the stop **forced**. The child in flight
receives `SIGTERM` and is reaped; the worker does not detach it (spec 121
section 3.4 rule 4). Nothing more is sent to the hub. An attempt or act the
child leaves without an outcome goes to reconciliation (spec 003 section
3.6.1) as rule 4 already says.

The worker writes its envelope with `stopped` `forced` and the same members,
and exits **1**: the stop was asked for, so it is not a failure (4), and
work may have been left unfinished, which is a finding.

### 3.4 How long a stop takes

A requested stop ends within **10 seconds** of the first signal. At the
bound it becomes forced. Ten seconds sits under launchd's default
`ExitTimeOut` of 20 seconds and systemd's default `TimeoutStopSec` of 90, so
the worker writes its own answer before either supervisor escalates to
`SIGKILL`.

### 3.5 What host status reads afterwards

The worker lock of spec 121 section 3.4 rule 1 is an advisory lock on an
open file, which the operating system releases when the process ends,
however it ends. After a requested stop, a forced stop or a crash,
`host status` reads `workerRunning` `no`, and a new `host run` is not
refused `worker-running`. The lock tells whether a worker runs, not how the
last one ended.

That is recorded in two places: the envelope of section 3.2,
and `worker.json`'s `lastStop` (section 6 item 4), which the worker sets to
`running` when it takes the lock and to the stop word when it writes its
envelope. `host status` answers `lastStop` beside `workerRunning`, so
`workerRunning` `no` with `lastStop` `running` reads as a crash.

## 4. Out of scope

- `SIGHUP` (a closed terminal), `SIGQUIT` and the rest: they keep the
  default, and a death by them is a crash.
- Signal handling in any other verb, including the child verbs the worker
  invokes.
- A goodbye message to the hub: the hub reads the host's absence from its
  missing heartbeats, as it does today.
- The supervisor's restart policy (launchd `KeepAlive`, systemd `Restart=`).

## 5. Resolved decisions

**2026-12-19: the request this spec encodes, as direction.** The supervising
session found that `host run` installs no `SIGINT` or `SIGTERM` handler and
asked for a draft amending spec 121 that settles the signals, the stop's
answer and exit code under spec 006 section 3.3, a second signal, the time
a stop may take, and what `host status` reads afterwards. Spec 121's section
5 is at its 200-line cap, so the amendment is this spec rather than an
entry there.

**2026-12-22 (owner's decision): the open items follow the recommendations.**
Items 1 to 4: `requested` and exit 0, a bound of 10 seconds, answers the hub
did not take counted and dropped, and `lastStop` recorded. A supervisor that
waits for the worker waits longer than the bound, since at 10 seconds the
worker is only then turning a requested stop into a forced one.
This entry records the owner's answers. It is not the ratification, which is
the owner's own signed act on the pull request.

**2026-12-22 (implementation): the library first.** This spec was `approved`
on `main` before this change, which implements it and ratifies nothing; the
two `extends` edges are the crates section 2 names. The stop itself, the
worker's checks and `worker.json`'s `lastStop` are built in the host crate and
tested there. `host run` does not handle a signal yet: the handler, the
envelope's members and `host status` follow as their own change, and until
then `SIGINT` and `SIGTERM` end the worker as before. The entries below say how
the library does it.

**2026-12-22 (implementation): the handler is in the binary.**
This completes what the entry above left open. The host crate
and the command library forbid `unsafe`, and a signal crate would be a new
dependency, so `crates/statecraft-cli/src/host_signals.rs` declares the three
C functions it needs, in the binary target, which allows them for that one
module. The handler writes one byte to a pipe and does nothing else.

**2026-12-22 (implementation): the worker's cycle has its own thread.** The
main thread waits for a signal or the cycle's own stop. With no act in flight
it answers a request at once and exits, which is how a heartbeat, a renewal,
an update check or a wait is abandoned. A child that only reads the host for a
heartbeat is sent `SIGTERM` and reaped then. An abandoned renewal may have
been granted: if the cell rotated the refresh token, the next `host run` needs
a new `host login`.

**2026-12-22 (implementation): when a stop is requested.** A stop is requested
from the moment the worker records the signal. Keeping a heartbeat's answer is
one step with the check before it: a signal that lands during that local write
is recorded after it, the answer stays kept and the answers that heartbeat
carried are not in `unacked`. An answer that arrives after the record is the
abandoned request's, and nothing of it is kept.

**2026-12-22 (implementation): what is in flight.** An act is in flight from
the moment the worker takes up its delivery, because its id is recorded as
answered before its verb is invoked (spec 121 section 3.6 rule 4), until its
answer has been offered once. Deliveries after it in the same acknowledgement
are not started; the hub holds them.

**2026-12-22 (implementation): each child leads its own process group.** A
terminal sends its interrupt to the whole foreground group, which would end
the act that section 3.2 rule 1 lets finish. The worker still waits for the
child and does not detach it. A supervisor that itself signals every process,
as systemd's default `KillMode=control-group` does, still reaches the child; a
unit for this worker wants `KillMode=mixed`.

**2026-12-22 (implementation): a child that ignores `SIGTERM`.** Section 3.3
gives no bound for reaping it. After 3 seconds it is killed, so the longest
stop is 13 seconds, under launchd's 20.

**2026-12-22 (implementation): `unacked` and `lastStop`.** `unacked` counts
answers that exist and that the hub did not confirm, those of an abandoned
heartbeat included; an act forced to end before it answered has none.
`lastStop` takes every stop word, not only this spec's two, and `host status`
reads `none` before any worker has run. A worker that cannot record `running`
does not start. An earlier release's `host status` refuses a `worker.json`
that carries the member.

**2026-12-23 (implementation): a test's scan for tokens makes its pass again.**
The tests list the host directory while a worker runs, and the worker replaces
its files, so a listed one could be gone when read. The scan repeats until one
pass has read every file it listed. No requirement or product code changes.

## 6. Open for the owner

Each closed item was closed by the owner on 2026-12-22 (section 5) as its
recommendation read; each is kept as a numbered item so references to it hold.

1. **The stop word and exit code.** Closed: `requested`, exit 0.
2. **The bound.** Closed: 10 seconds.
3. **Answers the hub did not take.** Closed: counted in `unacked` and dropped.
4. **Recording the last stop.** Closed: `worker.json` gains `lastStop` and
   `host status` answers it.

## Verification

Integration tests against the built binary and a fake hub, one per row of
section 3.2's table that a signal produces, are written by the implementing
change.

```verify:cli
cargo test -p statecraft-cli --locked --test host_login host_run_stop
cargo test -p statecraft-host --locked --test stop
```
