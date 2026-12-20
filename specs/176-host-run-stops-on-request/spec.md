---
id: "176-host-run-stops-on-request"
title: "host run answers SIGINT and SIGTERM as a requested stop, with an envelope and an exit code a supervisor can read"
status: draft
implementation: pending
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
depends_on:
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

This section is written to the recommendation of each item in section 6
(items 1 to 4). An item the owner answers otherwise changes the sections
its consequence names, at ratification.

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

## 6. Open for the owner

1. **The stop word and exit code.**
   (a) `stopped` `requested`, exit 0. (b) Exit 1 for every signalled stop.
   Recommendation: (a). The person or supervisor asked for the stop, and
   exit 0 is what systemd's `Restart=on-failure` reads as "do not restart".
   (b) makes every routine logout of a login item a finding.
   Consequence: sections 3.2 and 3.3 as written; with (b), the requested
   and forced rows of section 3.2's table differ only by word.

2. **The bound.**
   (a) 10 seconds. (b) No bound: wait for the act in flight however long.
   Recommendation: (a), under launchd's 20-second default, so the worker
   answers before `SIGKILL`. A relayed `land` that runs longer is then
   forced, and its own records say how far it got.
   Consequence: section 3.4 as written; with (b), a slow act can turn a
   requested stop into a supervisor's `SIGKILL` and no envelope.

3. **Answers the hub did not take.**
   (a) Counted in `unacked` and dropped. (b) Written to the host directory
   and sent in the next start's first heartbeat.
   Recommendation: (a) for this spec. The hub re-delivers an unanswered
   act, which a restarted worker refuses `act-replayed` (spec 121 section
   3.6 rule 4), so a lost answer reads as a refusal rather than vanishing.
   Consequence: section 3.2 step 2 as written; with (b), the host
   directory gains a pending-answers file and spec 121's directory list
   grows by one.

4. **Recording the last stop.**
   (a) The envelope only. (b) Also `worker.json` gains `lastStop` (a word,
   and `running` while a worker holds the lock), and `host status` answers
   it, so a stopped worker whose `lastStop` reads `running` is a crash.
   Recommendation: (b). A login item's standard output usually goes
   nowhere, and `host status` is where a tray app looks.
   Consequence: section 3.5 as written, and `host status --json` gains a
   member beside `workerRunning`; with (a), section 3.5 keeps only its
   first paragraph, R-5 drops `lastStop`, and a crash is told apart only by
   a supervisor that keeps the exit status.

## Verification

Integration tests against the built binary and a fake hub, one per row of
section 3.2's table that a signal produces, are written by the implementing
change.

```verify:cli
cargo test -p statecraft-cli --locked --test host_login host_run_stop
```
