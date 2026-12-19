---
id: "171-host-reports-last-input"
title: "A host in host mode reports when a person last gave it input, as lastInputAt in statecraft-cli/host-state/v1"
status: draft
implementation: pending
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
depends_on:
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

## 6. Open for the owner

1. **What counts as input.**
   (a) The operating system's last keyboard or pointer event at the host.
   (b) The last act a person took through statecraft at the host (a desk
   verb run at a terminal, input to a statecraft pane).
   (c) The later of the two.
   Recommendation: (a). It answers 010's question, whether a person is at
   the host, and it needs no record of what the person did. (b) misses a
   person who is at the host reading, and needs every verb to record its
   caller as a person.
   Consequence: section 3.2 as written; with (b), a new operator-act record
   in spec 053's terms and no OS read.

2. **Precision.**
   (a) Whole seconds. (b) Truncated to the minute.
   Recommendation: (a). 010's window is two minutes, and the minute loses up
   to half of it; the value goes only to the team's own cell.
   Consequence: with (b), section 3.1's example ends `:00Z` and the phone
   reads presence up to a minute late.

3. **Platforms other than macOS.**
   (a) Absent `unsupported` until a later spec measures a reading.
   (b) A Linux reading now, through the X screensaver extension where a
   display is present.
   Recommendation: (a). The hosts in use are macOS, and a Linux reading
   needs a display that a headless host does not have.
   Consequence: with (b), section 3.2 names the extension and a headless
   Linux host still reports `unsupported`.

4. **How the member is read.**
   (a) By the worker, from the operating system, as the one exception to
   spec 121 section 3.5's rule that members are read through verbs.
   (b) Through a new `host show --json` verb that the worker calls.
   Recommendation: (a). A verb that only the worker calls adds a surface
   and spec 006 entry and reads the same value.
   Consequence: with (b), this spec amends spec 006 for the verb.

## Verification

Unit tests in the worker's host-state builder, with the idle reading and
the clock injected, are written by the implementing change.

```verify:cli
cargo test -p statecraft-host --locked last_input_at
```
