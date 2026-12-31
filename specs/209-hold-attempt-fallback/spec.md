---
id: "209-hold-attempt-fallback"
title: "A candidate item carries its attempt, and goes once more without it where the hub does not know the member"
status: approved
implementation: in-progress
created: "2026-12-30"
summary: >
  Amends specs 129 and 186. Spec 186 lets a host send a candidate item's
  attempt, which a phone needs to offer Hold, only to a hub that admits the
  member, and no hub says whether it does. By the owner's decision of
  2026-12-30 the host sends it, and where the hub refuses the entry naming that
  member, sends the item once more without it. Each such fallback is shown in
  host status, because the same refusal could hide a mistake of the host's own.
  Items already open when a host is updated stay as they are.
amends:
  - "129-inbox-publisher"
  - "186-smaller-relayed-hold"
extends:
  # The publisher and its ledger.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # The item's rule for the member.
  - { spec: "038-hosted-client", unit: { kind: directory, path: "crates/statecraft-hosted/" }, nature: additive }
  # The text of `host status`.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "121-host-mode-and-hub-login"
  - "129-inbox-publisher"
  - "186-smaller-relayed-hold"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Every candidate item the host opens carries detail.attempt, the number of the attempt whose acceptance the item cites, as text of 1 to 10 decimal digits with no leading zero; no other kind of item carries it, and a value in another form is refused by the host before anything is sent."
    anchor: "3-1-what-is-sent"
  - id: "R-2"
    kind: requirement
    text: "Where the hub answers 422 with the member detail.attempt to a candidate item that carries it, the host sends that item once more without it, in the same cycle; any other refusal, and any refusal of the second entry, is treated as spec 129 section 3.8 has it."
    anchor: "3-2-the-fallback"
  - id: "R-3"
    kind: requirement
    text: "Each item sent without its attempt under R-2 is recorded with the word attempt-not-admitted, the member and the acceptance record's identity, and host status shows it, in text and in --json, while that item is open on that acceptance."
    anchor: "3-3-what-an-operator-sees"
  - id: "I-1"
    kind: invariant
    text: "An item the hub already holds for an acceptance is not changed to add an attempt: a replay sends it as the ledger holds it."
    anchor: "3-4-items-already-open"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.5's table gives the result that row names, against a loopback test hub."
    anchor: "3-5-scenarios"
    inputs:
      - "crates/statecraft-hosted/src/items.rs"
      - "crates/statecraft-host/src/publish.rs"
      - "crates/statecraft-host/src/publish/candidate.rs"
      - "crates/statecraft-host/tests/publish_cycle.rs"
---

# 209: A candidate's attempt, and a hub that does not know it

## 1. Purpose

A phone can offer Hold on a candidate only when the item names the attempt
(spec 186 section 3.3). The host's relay has taken such a hold since v0.3.0, but
no release sends the attempt yet. Spec 186 R-2 allows it "only to a cell whose
hub admits the member", because an older hub refuses the whole entry, and leaves
open how the publisher knows. A hub announces nothing of the kind.

This spec answers that: the host asks by sending.

## 2. Territory

The publisher in `crates/statecraft-host/` and the item's rules in
`crates/statecraft-hosted/`. No unit is claimed. The change that builds this
adds the `extends` edges it needs.

## 3. Behavior

### 3.1 What is sent

A `candidate` item is opened with `detail.attempt`: the number of the attempt
whose acceptance the item cites, in the form spec 186 section 3.4 gives. The
host checks the form itself, as it checks every member (spec 129 section 5,
2026-12-22), so a wrong value is never sent.

In spec 186 R-2 and section 3.4, "only to a cell whose hub admits the member"
is replaced by section 3.2 here. The rest stands: only a release that contains
spec 186's relay change sends it, and in that form.

No acceptance command of spec 129 or spec 186 is replaced, so this spec declares
no `amends_verification`. Spec 186 is `pending`, its commands test the relay
alone, and it says R-2 has nothing to test until a publisher sends the member
(its section 5, 2026-12-23).

### 3.2 The fallback

A hub that does not know the member answers `422` with `member`
`detail.attempt`, and takes nothing. The host then sends the same item once more
without the member, in the same cycle. Its publish id is the same, since the id
does not cover `detail` (spec 129 R-4).

This is an exception to the row of spec 129 section 3.8 for an entry refused
`422`. It holds for this member and this kind alone. The host reads the answer's
`member`, never its `error` text. A `422` naming another member refuses the
entry as before, and so does any refusal of the second entry.

### 3.3 What an operator sees

The hub gives the same answer when it knows the member and finds the value
wrong, or the item of another kind. Section 3.1 keeps the host from sending
either, but a fallback would hide a mistake there. So each one is recorded, and
`host status` shows it: `attempt-not-admitted`, the member, and the acceptance
record's identity. It stands while the item is open on that acceptance.

On an older hub this says why a card has no Hold. On a hub known to take the
member, it means a fault in the host.

### 3.4 Items already open

An item the hub holds when the host is updated stays without an attempt. So does
one that was sent under section 3.2, after its hub is updated. A repeated `open`
with the same digest changes nothing at the hub (spec 129 R-4), and that contract
does not change.

Such a card shows no Hold and says why (spec 186 section 3.3), until the item
closes or the candidate is accepted again, which gives it a new subject. The
hold at a desk is there meanwhile.

### 3.5 Scenarios

| Case | Required result |
|---|---|
| A candidate opens, the hub knows the member | One entry, with `detail.attempt`; nothing in `host status` |
| A run's second attempt is accepted | The item carries `2` |
| The hub answers `422`, member `detail.attempt` | The item is sent once more without it and is open; `attempt-not-admitted` in `host status` |
| The second entry is refused too | Refused as spec 129 section 3.8 has it; no third entry |
| The hub answers `422`, another member | Refused as before; no second entry |
| The first entry's answer is lost | Sent again unchanged, with the attempt |
| A replay over an item held without an attempt | Sent as the ledger holds it, without one |
| The candidate is accepted again on a hub that now knows the member | The item carries the attempt, and the word is gone from `host status` |
| Any other kind | Never carries `attempt` |

## 4. Out of scope

- The cell, its hub and the card: the platform's half.
- Any other member an older hub may not know. `recordedAt` keeps its own rule
  (spec 129 section 5, 2026-12-23).
- A hub that announces what it takes.

## 5. Resolved decisions

**2026-12-30 (owner's decision): send it, and fall back.** The owner took the
recommendation: the host sends the attempt, and on a `422` that names it sends
the item once more without it, as it does for `recordedAt`. The cost is one
refused call for each item opened on an older hub. Not chosen: a hub that
announces the member, which needs a change of the platform's contract first.

**2026-12-30 (owner's decision): items already open keep their shape.** Not
chosen: a hub that fills in a missing attempt from a repeated `open`, which
would change what a repeated `open` means.

**2026-12-30: one member, matched exactly.** The hub stops at the first member it
refuses, so another fault may be named first. The entry is then refused without a
fallback, because going without the attempt would not cure that fault.

**2026-12-30 (owner's decision): approved, with the line in `host status`.** The
draft added one part the owner had not been asked about: each fallback is
recorded and shown as `attempt-not-admitted` (R-3, section 3.3). The owner
approved this spec with it.

**2026-12-31: choices the implementing change made where this spec is silent.**
- The word is one of the publisher's refusals of its project in `host status
  --json`; the text names each, with its member and its acceptance record, after
  the count.
- A second entry whose answer is lost is owed as it was sent, without the
  attempt, and the word appears once that item is open.
- After a lost ledger the hub's list does not say whether an item has an
  attempt, so the item is taken up, and replayed, without one. A word said of it
  is lost with the ledger.

## 6. Open for the owner

Nothing.

## Verification

```verify:cli
cargo test -p statecraft-hosted --locked --test items
cargo test -p statecraft-host --locked --test publish
cargo test -p statecraft-host --locked --test publish_cycle
cargo test -p statecraft-cli --locked --lib host_mode
```
