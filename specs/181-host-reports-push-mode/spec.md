---
id: "181-host-reports-push-mode"
title: "A host reports whether its items may buzz a phone, as pushMode in statecraft-cli/host-state/v1"
status: approved
implementation: in-progress
created: "2026-12-22"
summary: >
  Amends spec 121. A person can want one host's questions never to buzz the
  phone, or always to, whether or not someone is at that host. This spec adds
  one member, pushMode, to the host-state type: auto, always or never, auto
  when nothing was chosen, and absent with a reason when the stored choice
  cannot be read. It concerns notifications only, and has no effect until
  platform spec 010 reads it.
amends:
  - "006-command-surface"
  - "121-host-mode-and-hub-login"
extends:
  # Section 3.1: the stored choice, and the member of the host-state type.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # Section 3.1: host notify, and the member of host status --json.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "121-host-mode-and-hub-login"
obligations:
  - id: "R-1"
    kind: requirement
    text: "statecraft-cli/host-state/v1 gains the member pushMode: auto, always or never; auto when no choice is stored; {\"absent\": \"unreadable\"} when the stored choice cannot be read or is none of the three words."
    anchor: "3-1-the-member"
  - id: "R-2"
    kind: requirement
    text: "The worker reads the choice when it builds each heartbeat and never fills it from an earlier one."
    anchor: "3-1-the-member"
  - id: "R-3"
    kind: requirement
    text: "host notify auto, always or never stores the choice in one owner-only file of the host directory, and host status --json answers the same value as pushMode."
    anchor: "3-1-the-member"
  - id: "I-1"
    kind: invariant
    text: "pushMode concerns notifications only: it changes no item, card, expiry, act or refusal."
    anchor: "3-1-the-member"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.3's table gives the member value that row names in the next host-state value."
    anchor: "3-3-scenarios"
    inputs:
      - "specs/121-host-mode-and-hub-login/spec.md"
---

# 181: The host reports its push mode

## 1. Purpose

A person can want one host's questions never to buzz the phone, or always to
buzz it, whether or not someone is at that host. The prototype has this:
`auto`, `always` or `never`, chosen in the tray and carried in the heartbeat as
`push` (statecraft-host `crates/host-proto/src/lib.rs` `PushMode`,
`crates/host-core/src/presence.rs`). `statecraft-cli/host-state/v1` has no such
member, and platform spec 010 section 3.4 has no per-host choice: it has the
presence delay, and a person's quiet setting per item kind.

## 2. Territory

The `statecraft-cli/host-state/v1` type of spec 121 section 3.5 and the worker
that fills it, in `crates/statecraft-host/`. This spec claims no unit of its
own and extends that crate. It also
adds a verb and a member of `host status --json` in `crates/statecraft-cli/`,
so this spec amends 006 too.

## 3. Behavior

### 3.1 The member

`hostState` gains `pushMode`, for every kind of item the host raises:

| Value | Meaning |
|---|---|
| `"auto"` | An item from this host buzzes by platform 010 section 3.4's rule for its kind, the presence delay of a question included. |
| `"always"` | It buzzes when it opens, whether or not a person is at the host. |
| `"never"` | It does not buzz. It is still listed. |
| `{ "absent": "unreadable" }` | The choice is stored but cannot be read, or is none of the three words. |

1. With no choice stored the member is `"auto"`: nothing chosen is a known
   answer, not an absent one.
2. The choice is the host's, not a person's: it applies to everyone the item
   would buzz.
3. It is a statement about notifications only. It changes no item, card,
   expiry or act, and no refusal.
4. The type stays `v1`: a reader that does not know the member ignores it, as
   spec 171 section 3.1 reasons for its own.
5. The worker reads the choice when it builds each heartbeat, so a change
   takes effect at the next one, and never fills it from an earlier heartbeat.

A person sets it with `host notify <auto|always|never>`, which writes one
owner-only file in the host directory, and `host status --json` answers it as
`pushMode`. The verb needs no enrolment and sends nothing. The worker reads the
choice through `host status`, as spec 121 section 3.5 reads members through
verbs.

The prototype reads an unreadable or unknown stored word as `auto`. Here it is
sent as absent, as spec 121 section 3.5 requires, and the reader decides.

### 3.2 What the reader does

This is a platform change and not this spec's.

Platform spec 010 section 3.4 needs an amendment before the member has any
effect. Proposed content:

- `always` skips the presence delay; `never` sends no buzz; `auto`, absent and
  any other shape apply today's rule.
- The 30-second coalescing holds in every mode.
- A person's quiet setting for a kind still wins over `always`.
- A withdrawal push (B-6) is still sent for a notification already on a phone
  when the mode changes to `never`.

These match the prototype's `push_decision` (statecraft-host
`crates/hub/src/lib.rs`), except the last, since the prototype sends no
withdrawal.

### 3.3 Scenarios

| Given | `pushMode` |
|---|---|
| Nothing stored | `"auto"` |
| `never` stored | `"never"` in the next heartbeat |
| A stored word outside the three | `{ "absent": "unreadable" }` |
| The stored choice cannot be read | `{ "absent": "unreadable" }`, not the previous heartbeat's value |

## 4. Out of scope

- The platform's amendment (section 3.2).
- The tray's setting, which spec 180's tray gains after this is built.
- A person's quiet setting for each item kind, which is platform spec 010's.

## 5. Resolved decisions

**2026-12-22 (owner's decision): push mode becomes a host-state member.** The
decision names the member's place, not its name, its storage or which kinds it
covers; section 6 holds those. The contract comes first, then the platform's
amendment, then the tray's setting.

**2026-12-25 (owner's decision, "go with all your recommendations").** Items 1 to 4
of section 6 as recommended: the name is `pushMode`, a verb sets it and not a
file the tray writes, it covers every kind the host raises, and an absent value
may buzz. Cost: a host set to `never` can buzz while its choice is unreadable.
Sections 2 and 3.1 and R-3 now state the verb.

**2026-12-25: the verb is `host notify`.** Item 2 gave `host push` as an example.
No verb but `land push` may hold the word: founding decision `F-02` keeps
publication from every other verb, and a test of the command tree refuses the
spelling. This verb sends nothing, so it takes another name.

**2026-12-25 (implementation): what section 3.1 left open.** The file is
`notify` in the host directory and holds the word and a newline. It is not
`push-mode`: the prototype's tray writes a file of that name in the same
directory. When `host status` itself does not answer, the choice was not read,
and the member is `{ "absent": "unreadable" }`.

## 6. Open for the owner

Nothing is open: items 1 to 4 are answered in section 5 and kept as written.

1. **The name.** (a) `pushMode`. (b) `push`, as the prototype's heartbeat.
   Recommendation: (a): beside `update` and `halt`, `push` reads as an event.
   Consequence: naming only; no reader exists yet.

2. **How the choice is stored and set.**
   (a) A verb, for example `host push <auto|always|never>`, writing one
   owner-only file in the host directory; `host status --json` answers it as
   `pushMode`; the worker reads it through that verb. (b) A file the tray
   writes, as the prototype does.
   Recommendation: (a). Spec 121 section 3.5 reads members through verbs, a
   host without a tray needs a way to set it, and spec 180 section 3.1 keeps the tray
   out of the host directory.
   Consequence: with (a), spec 006 gains a verb and `host status` gains a
   member; with (b), spec 121 gains a second exception beside spec 171's.

3. **Which kinds it covers.**
   (a) Questions only. (b) Every item kind that comes from the host.
   Recommendation: (b). The prototype's `never` silences every kind it has, and
   a person who silences a host does not expect its updates to buzz.
   Consequence: with (a), section 3.1's rows and section 3.2's rule read "a
   question from this host". `always` differs from `auto` only
   for questions either way, since only questions have the presence delay.

4. **Whether an absent value may buzz.**
   (a) Read as `auto`. (b) Read as `never`.
   Recommendation: (a). A failed read should not hide a question that expires.
   Consequence: with (a), a host set to `never` can buzz while its choice is
   unreadable.

## Verification

The first line covers the worker's reading, the second the verb, `host status`
and a heartbeat through the binary.

```verify:cli
cargo test -p statecraft-host --locked push_mode
cargo test -p statecraft-cli --locked --test host_login push_mode
```
