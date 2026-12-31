---
id: "186-smaller-relayed-hold"
title: "A relayed hold is bound to the attempt its signed act names, and to nothing the review record holds"
status: approved
implementation: complete
created: "2026-12-22"
summary: >
  Amends specs 121, 126 and 129. By the owner's decision of 2026-12-22 review.hold
  names repository, run and attempt only, so a phone can hold a run whose
  review is unknown. The worker, which would refuse that act today, passes the
  attempt from the signed act and the other two operands only when it carries
  them. The desk's hold and a relayed land do not change.
amends:
  - "121-host-mode-and-hub-login"
  - "126-expected-state-operands"
  - "129-inbox-publisher"
extends:
  # Section 2: the hold row of the relayed-act table.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # Its test through the built binary.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "082-judges-and-decision"
  - "121-host-mode-and-hub-login"
  - "126-expected-state-operands"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A relayed review.hold passes --expect-attempt from its signed subject, passes --expect-acceptance and --expect-decision only where that subject carries acceptance_digest and decision_in_force, and takes no operand from the relayed body's unsigned expect member; one whose signed subject names no attempt is refused expectation-missing, and one whose attempt, acceptance_digest or decision_in_force is present in another form is refused body-invalid; nothing is invoked."
    anchor: "3-1-the-relayed-hold"
  - id: "R-2"
    kind: requirement
    text: "A candidate item's detail.attempt is sent only from a release that contains this relay change and only to a cell whose hub admits the member, as text of 1 to 10 decimal digits with no leading zero."
    anchor: "3-4-the-order-of-release"
  - id: "I-1"
    kind: invariant
    text: "review hold at a desk, review land at a desk and relayed, and every other relayed act are unchanged."
    anchor: "3-2-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.5's table gives the result that row names."
    anchor: "3-5-scenarios"
    inputs:
      - "crates/statecraft-host/tests/relay.rs"
      - "crates/statecraft-cli/tests/relay_expect.rs"
---

# 186: The smaller relayed hold

## 1. Purpose

Today `review.hold` is signed over the review's own digests, so while the
review is unknown a phone has nothing to sign and offers no Hold. The owner
decided on 2026-12-22 (item 49) that its subject becomes repository, run and
attempt. The platform's half is a draft amendment of its specs 009, 010 and
011; this is the host's half.

## 2. Territory

The relayed-act table in `crates/statecraft-host/`. No unit is claimed.

## 3. Behavior

### 3.1 The relayed hold

In spec 121 section 3.6 the hold row reads:

| Relayed act | Platform 009 kind (decision) | Class | Verb invoked |
|---|---|---|---|
| hold | `review.hold` | withdraws | `review hold <path> <run-id> <operator> <reason> --expect-attempt <n>`, and `--expect-acceptance <d>` and `--expect-decision <d>` each only where the act's signed subject carries it (spec 082; spec 126; spec 186) |

Rule 3 of that section gains, at its end:

> **A hold is the exception.** Its operands come from the act's signed
> subject alone, never from the relayed body. `attempt` is required, and a
> hold without it is refused `expectation-missing`. `acceptance_digest` and
> `decision_in_force` are passed where the subject carries them and are not
> asked for where it does not. One of the three that is present in another
> form is refused `body-invalid`: read as absent, it would drop a
> comparison the person signed.

In spec 121 section 3.13, `hold` leaves the row "with no expected-state
operands", and this row is added:

| Case | Required result |
|---|---|
| `hold` whose signed subject names no attempt, whatever the body's `expect` holds | `refused expectation-missing`; nothing invoked. |

R-4 of spec 121, and the entries in section 5 of specs 121 and 126 that say a
relayed act always carries the operands, read for a hold as this section does.

### 3.2 What does not change

`review hold` at a desk keeps its three optional operands and `review land` its
own. A hold still needs no passkey and waives no finding.

### 3.3 What a smaller hold can do

- **It replaces a land.** It no longer names the decision in force, so a phone
  hold replaces a land recorded at a desk just before it, until delivery begins
  (spec 082 section 3.6 lets an operator replace any decision). This is the
  withdrawing direction. The platform's card shows the decision in force when
  it knows it; a card without an attempt shows no Hold and says why. After delivery a hold is refused `delivered`, except on a failed
  delivery (spec 087 section 3.3).
- **It binds to what the host holds, not to what the person saw.** The record
  names the candidate and acceptance in force when the hold arrives. A later
  acceptance of the same attempt leaves the run undecided (spec 082 section
  3.6), so the hold does not stop that one.
- **It starts nothing itself,** but as after any hold with findings, a running
  loop may then rework the run (spec 083).

### 3.4 The order of release

The hub accepts `detail.attempt` on a `candidate` item; this change is
released, taking both shapes; the hosts are updated; then the cell builds the
new shape.

`detail.attempt` is the sign that a host takes the new shape. No release may
send it on a `candidate` item (spec 129's later part, not built yet) unless it
contains this relay change, and the cell builds the new shape only from the
item's own `detail.attempt`. What remains is a host downgraded after it
published.

It is text: the attempt's number in 1 to 10 decimal digits with no leading
zero. It is sent only to a cell whose hub admits it, because an older hub
refuses the whole entry and the item with it. A hub announces nothing of the
kind today, so the order above is what keeps this rule until spec 129's later
part says how the publisher knows. This change sends no `candidate` item; the
test of R-2 comes with the publisher that does.

An older host refuses a new-shape act before it invokes any verb, so the act is
never half applied, but the landing is not stopped. That host has also recorded
the act id as answered, so after an update the person holds again. Read, not
run, at `5e197a20` and v0.2.0: `expectation-missing`.

### 3.5 Scenarios

| Case | Required result |
|---|---|
| New shape, the attempt is the latest, whatever `expect` also holds | `review hold` invoked with `--expect-attempt` and no other operand; `ok` |
| New shape, a desk land recorded just before, delivery not begun | The hold is the decision in force |
| New shape, the run has no acceptance | The hold is recorded |
| Old shape | All three passed: `ok`, or `stale-decision` with nothing appended where the decision has moved |
| Either shape, a newer attempt exists | Refused `stale-attempt`; nothing appended |
| No `attempt` in the subject, one in `expect` | Refused `expectation-missing`; nothing invoked |
| `decision_in_force` present and not text | Refused `body-invalid`; nothing invoked |

## 4. Out of scope

The act's bytes, the card and the hub (the platform's half); a `candidate`
item's `detail.attempt` itself (spec 129's later part, under section 3.4's rule); the relayed land (draft 183).

## 5. Resolved decisions

**2026-12-22 (owner's decision, item 49): a smaller `review.hold` subject**, as
section 1 says, so Hold is offered when the review is unknown; its own change.

**2026-12-23 (owner's decision, item 127, "as recommended"): a hold's attempt comes
only from the signed subject.** Former section 6 item 1, as section 3.1 is
written.
The attempt is all that binds a hold, and a value nobody signed could otherwise
aim it at another attempt. An honest cell signs it in both shapes.

**2026-12-23 (agreed with the platform's half): `detail.attempt` is an
obligation.** R-2 states section 3.4's rule, with the member's form and which
cells may be sent it. Section 3.3 says what a card without an attempt shows.

**2026-12-23 (implementation): the relay's half.** A digest has one of two
forms, `none` or 64 lowercase hexadecimal digits, and an attempt is an integer
that is not negative; every other form is `body-invalid`. This change sends no
`candidate` item, so R-2 has nothing to test here yet (section 3.4).

## 6. Open for the owner

Nothing.

## Verification

```verify:cli
cargo test -p statecraft-host --locked --test relay relayed_hold_
cargo test -p statecraft-cli --locked --test relay_expect relayed_hold_
```
