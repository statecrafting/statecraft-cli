---
id: "171-host-reports-last-input"
title: "A host in host mode reports when a person last gave it input, as lastInputAt in statecraft-cli/host-state/v1"
status: approved
implementation: complete
created: "2026-12-19"
summary: >
  Amends spec 121. Platform spec 010 delays a question's buzz while a person
  is present at the host the question came from, and reads presence as input
  within the last two minutes (010 M-9). Spec 121's host report carries the
  host's heartbeat time, which says the host is alive, not that a person is
  at it. This spec adds one member, lastInputAt, to the host-state type: the
  time of the last keyboard or pointer input the operating system reports
  at the host, in whole seconds of UTC, null until any input has come since
  the worker started, and absent with a reason where the platform gives no
  reading.
amends:
  - "121-host-mode-and-hub-login"
extends:
  # Section 2: the member and the worker that fills it.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # The operating system's reading, which the `host run` binding hands the
  # worker (section 5).
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "121-host-mode-and-hub-login"
obligations:
  - id: "R-1"
    kind: requirement
    text: "statecraft-cli/host-state/v1 gains the member lastInputAt: a string in RFC 3339 UTC form with whole seconds and the suffix Z, giving the time of the last keyboard or pointer input the operating system reports at the host; null when no such input has come since the worker started; {\"absent\": \"<reason word>\"} when the host has no reading, unsupported where the platform offers none and unreadable where the read failed."
    anchor: "3-1-the-member"
  - id: "R-2"
    kind: requirement
    text: "On macOS the reading is the HIDIdleTime of the IOHIDSystem service, subtracted from the heartbeat's own clock and truncated to the second; on every other platform the member is absent unsupported. The worker reads it directly, the one host-state member not read through a verb's --json answer, and never fills it from an earlier heartbeat."
    anchor: "3-2-the-reading"
  - id: "R-3"
    kind: requirement
    text: "lastInputAt carries a time and nothing else: no key, pointer position, application, window or pane, and no count of inputs; input to a statecraft pane is not distinguished from any other input."
    anchor: "3-3-what-it-does-not-carry"
  - id: "V-1"
    kind: verification
    text: "With an injected idle reading the host-state value carries lastInputAt as the heartbeat clock minus the idle time, truncated to the second in RFC 3339 UTC; null when the idle time exceeds the worker's age; absent unsupported on a platform with no reading and absent unreadable when the read fails; and no heartbeat reuses an earlier reading."
    anchor: "verification"
    inputs:
      - "specs/121-host-mode-and-hub-login/spec.md"
      - "crates/statecraft-host/tests/worker.rs"
      - "crates/statecraft-cli/tests/host_login.rs"
---

# 171: The host reports when a person last gave it input

## 1. Purpose

Platform spec 010 (the phone surface) buzzes a question when it opens,
unless a person is present at the host the question came from. Then the
buzz waits three minutes and is dropped if the question is settled at the
desk meanwhile. It reads presence as input at that host within the last two
minutes, and names the member it needs from the host as `lastInputAt`
(010 M-9; its 2026-12-07 decision on the `hostState` member shapes). Until
the member exists the delay does not apply and every question buzzes when
it opens.

Spec 121 section 3.5 sends the host's heartbeat, and the hub keeps the
heartbeat's time as the host's presence. That time says the host is alive.
It does not say a person is at it: a host left logged in overnight beats
every fifteen seconds. This spec adds the member 010 reads.

## 2. Territory

The `statecraft-cli/host-state/v1` type of spec 121 section 3.5, which
spec 121 owns, and the worker that fills it. No new verb, record or file.
The build is in spec 121's worker, `crates/statecraft-host/` (spec 121
section 2), which that spec's change writes; this spec claims no unit of
its own.

## 3. Behavior

### 3.1 The member

`hostState` gains one member, `lastInputAt`, beside spec 121 section 3.5's
table:

| Value | Meaning |
|---|---|
| `"2026-12-19T08:14:03Z"` | the last keyboard or pointer input at the host, RFC 3339 in UTC with whole seconds and the suffix `Z` |
| `null` | no such input has come since the worker started |
| `{ "absent": "unsupported" }` | the platform gives no reading |
| `{ "absent": "unreadable" }` | the read failed this heartbeat |

The name and the reading as a time match platform 010's 2026-12-07 decision,
which reads `lastInputAt` as M-9's member and reads any absent value or
other shape as unknown. A value of `null` is a known answer: nobody has
been at the host since the worker started, so a question buzzes at once.
The type stays `v1`: a reader that does not know the member ignores it, as
spec 121 section 3.5 already allows.

### 3.2 The reading

On macOS the worker reads the `HIDIdleTime` property of the `IOHIDSystem`
service, the nanoseconds since the last keyboard or pointer event, takes it
from the clock it stamps the heartbeat with, and truncates the result to the
second. When the idle time is longer than the worker has been running, the
member is `null`, so the report never says more about the time before the
worker started than that nobody was there since.

Every other platform reports `{ "absent": "unsupported" }`. A Linux desktop
has readings (an X screensaver extension, a Wayland idle protocol), but
none that a headless host or a host without a session offers, and a host
is often headless; a later spec may add one.

Spec 121 section 3.5 reads every member through a verb's `--json` answer.
`lastInputAt` is the one exception: no verb or record holds it, and it is
read when the heartbeat is built, by the worker, from the operating system.
As for every member, a failed read is reported absent and never filled from
an earlier heartbeat.

### 3.3 What it does not carry

The member is a time. It carries no key, pointer position, application,
window or pane, and no count of inputs. Input to a statecraft pane is not
told apart from any other input: the phone asks whether a person is at the
host, not what they are doing.

## 4. Out of scope

- The two-minute presence window, the three-minute buzz delay and the
  coalescing: platform 010's constants, applied by the hub and the phone.
- Presence at the phone, or at any surface other than the host.
- A Linux or Windows reading (section 3.2).
- Any change to the heartbeat period or to what the hub keeps as the host's
  liveness.

## 5. Resolved decisions

**2026-12-19: the request this spec encodes, as direction.** Platform spec
010 M-9 lists `lastInputAt` as a member it needs from cli spec 121's
host-state type, and its 2026-12-07 decision reads the hub's `hostState`
with `lastInputAt` as that member. The supervising session asked for a
draft that states what counts as input and that the value is null until
there has been any, with the name and type checked against platform 010
M-9 and 011. Platform 011 (the attention inbox) names no presence member;
its items are settled by the host's publish, and it reads nothing from
`lastInputAt`.

**2026-12-22 (owner's decision): the open items follow the recommendations.**
Items 1 to 4: the operating system's last keyboard or pointer event, whole
seconds, `unsupported` on every platform but macOS, and read by the worker as
the one exception to spec 121 section 3.5.
This entry records the owner's answers. It is not the ratification, which is
the owner's own signed act on the pull request.

**2026-12-22 (implementation): the read is a C call in the binary.** The host
crate builds the member from a reading it is handed, and forbids `unsafe`. The
reading is `crates/statecraft-cli/src/host_idle.rs`, a module of the binary
target that declares the IOKit and Core Foundation functions it calls, so no
dependency is added. A child such as `ioreg` was the alternative; the worker
runs no program but this one (spec 121 section 3.4 rule 3).

**2026-12-22 (implementation): one clock, in whole seconds.** The worker's
clock counts whole seconds, and the heartbeat, the worker's start and this
member all use it. The member can therefore read one second earlier than the
input, and differ by one second between two heartbeats with no input between
them. The clock and the idle time are read together, before the verbs are. A
clock set back below the worker's start reads `null`.

## 6. Open for the owner

Each closed item was closed by the owner on 2026-12-22 (section 5) as its
recommendation read; each is kept as a numbered item so references to it hold.

1. **What counts as input.** Closed: the operating system's last keyboard or
   pointer event at the host.
2. **Precision.** Closed: whole seconds.
3. **Platforms other than macOS.** Closed: `unsupported` until a later spec
   measures a reading.
4. **How the member is read.** Closed: by the worker, from the operating
   system.
5. **A locked screen.** Open. The prototype counted a person as present only
   while the last input was recent and the screen was not locked. This member
   carries the input alone, so a person who locks the screen and leaves reads
   as present for up to platform 010's two minutes, and a question that opens
   then waits its three minutes before it buzzes.
   (a) Leave it: the delay is bounded, and no question is lost. (b) A later
   spec adds a member for the lock, once its reading is measured on a locked
   screen, and platform 010 reads it.
   Recommendation: (b), after the member of this spec is in use.
   Consequence: nothing in this spec changes either way.

## Verification

Unit tests in the worker's host-state builder, with the idle reading and
the clock injected, are written by the implementing change.

```verify:cli
cargo test -p statecraft-host --locked last_input_at
cargo test -p statecraft-cli --locked --test host_login host_run_last_input
```
