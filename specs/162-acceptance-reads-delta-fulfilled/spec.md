---
id: "162-acceptance-reads-delta-fulfilled"
title: "Acceptance reads spec-spine's delta report 0.3 and places `fulfilled` as no member"
status: approved
implementation: complete
created: "2026-12-17"
summary: >
  Amends spec 005. spec-spine's spec 219 adds a thirteenth delta class,
  `fulfilled`, carried instead of `authority` for exactly two changes proven
  against the merge base: a path written under a unit the base's corpus
  declared `planned: true`, and a `spec.md` whose only edge change is dropping
  that flag from units the head resolves. The report's schema moves to 0.3.0.
  This build reads `0.1` and `0.2` only and places eleven classes, so a report
  from an engine carrying 219 is refused as a schema it does not read. This
  spec reads `0.3`, places `fulfilled` as no member, and changes nothing else
  in section 3.3.2's table.
amends:
  - "005-acceptance-and-evidence"
extends:
  # Section 2: the schema lines, the known classes and the reading in delta.rs.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-acceptance/" }, nature: additive }
depends_on:
  - "005-acceptance-and-evidence"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The delta reader reads a report whose schema is on the 0.1, 0.2 or 0.3 line, and refuses any other line, including 0.30.0, as a schema this build does not read."
    anchor: "3-1-the-schema-lines-read"
  - id: "R-2"
    kind: requirement
    text: "The class `fulfilled` is placeable and reads as no member of 001 section 3.5's set; every other class reads as before this spec."
    anchor: "3-2-fulfilled-is-no-member"
---

# 162: Acceptance reads spec-spine's delta report 0.3 and places `fulfilled` as no member

## 1. Purpose

spec-spine spec 219 (statecrafting/spec-spine, approved 2026-12-16) exists so a
spec ratified with its territory declared `planned: true` can be implemented by
an unattended run whose candidate carries no `authority` class for that reason.
Measured there on 2026-12-03: every candidate that writes a planned directory
is classed `authority` on each written file, because the base index holds no
owner for it, and the candidate the gate accepts also carries `authority` on
its `spec.md`, because dropping the flag is an edge change as parsed. Section
3.3.2 reads `authority` as the policy member, so such a candidate is never
accepted on its own suite.

219 answers with a class, `fulfilled`, that replaces `authority` for exactly
those two changes, and moves `DELTA_SCHEMA_VERSION` to `0.3.0`. Its section 4
leaves the reading to this product: "statecraft-cli's acceptance keeps a closed
class list and fails closed on a token it has not read. Adding `fulfilled` to
that list is its change."

Today `READS_DELTA_SCHEMAS` is `["0.1", "0.2"]` and `KNOWN_CLASSES` holds
eleven tokens (`crates/statecraft-acceptance/src/delta.rs:54`, `:68`). A report
from an engine carrying 219 is refused under section 3.3.3 case 2, so every
acceptance on a candidate classified by it would read `not-recorded`. spec-spine
holds statecraft-cli's contract as test data (its spec 170), and that test
refuses 219's build until this product reads `0.3`.

## 2. Territory

`crates/statecraft-acceptance/src/delta.rs`, under 005's establishing claim on
`crates/statecraft-acceptance/`: the schema lines, the known classes and the
reading.

## 3. Behavior

### 3.1 The schema lines read

`READS_DELTA_SCHEMAS` MUST be `["0.1", "0.2", "0.3"]`. A `0.3.z` report is read
as `0.2.z` is; its `fulfilled` member (219 section 3.4) is not read. A report on
any other line, `0.4.0` and `0.30.0` included, is refused as today.

### 3.2 `fulfilled` is no member

Section 3.3.2's table gains one row:

| 088 class | Read here as |
|---|---|
| `fulfilled` | **no member.** The declaration it rests on is the merge base's own: the planning spec and its planned unit are read from the base's corpus under the base's rules, and the head must match them exactly (219 sections 3.2 and 3.3). It carries no change to the edges that decide which spec governs a unit that the base did not already state. |

`fulfilled` joins `KNOWN_CLASSES`, so it is placeable, and [`reading_of`]
returns `NotAMember` for it on every path.

A path or `spec.md` that carries `fulfilled` beside another class is read by
that other class as before. In particular the change that drops the flag
usually flips `implementation` in the same `spec.md`, and that `lifecycle` is
still the policy member; this spec does not change that row (section 6).

### 3.3 Nothing else moves

`relocation` stays unplaced, the other eleven rows are unchanged, and no
evidence record's shape changes.

## 4. Out of scope

- Placing `relocation` (spec-spine 142), which section 3.3.2 still leaves
  unplaced.
- Moving the spec-spine pin. The pin moves to a release that carries 219 in its
  own change; until then no report this product reads carries `0.3`.
- The `lifecycle` row (section 6).

## 5. Resolved decisions

**2026-12-17 (owner's decision): ratified as drafted.** Section 3 already
states both section 6 recommendations, so they stand: `fulfilled` is no
member, and the `lifecycle` row is left as it is, to be decided separately.

**2026-12-19 (implementation): the refused schema in the negative case
moves.** The negative test `an_envelope_this_build_does_not_read_is_refused_and_says_why`
used `0.3.0` as a schema this build does not read; `0.3.0` is now read, so
the test names `0.4.0`, the next line section 3.1 refuses.

## 6. Open for the owner

1. **`fulfilled` is no member.** Closed by the owner on 2026-12-17 (section 5). Recommendation: as section 3.2 states;
   consequence: a candidate that writes planned territory and keeps its
   `spec.md` lifecycle unchanged is judged by its other classes alone. The
   alternative, reading it as the policy member like `authority`, leaves 219
   with no effect here.
2. **The lifecycle flip in the same change.** Closed for this spec by the owner on 2026-12-17 (section 5); the row itself stays open. spec-spine's gate refuses a
   planned unit that resolves (`L-012`) unless the flag is dropped, and refuses
   the flag on a complete spec (`L-011`), so the candidate it accepts drops the
   flag and usually flips `implementation: complete` together. That flip is
   `lifecycle`, which section 3.3.2 reads as the policy member, so such a
   candidate is still not accepted on its own suite. Recommendation: leave the
   row as it is in this spec and decide it separately, since it applies to
   every build, not only one that writes planned territory; consequence: this
   spec removes the `authority` reason and leaves the `lifecycle` one
   standing.

## Verification

Unit tests in `delta.rs` read a `0.3.0` report, refuse `0.4.0` and `0.30.0`,
read `fulfilled` as no member and placeable, and leave every other class's
reading unchanged.

```verify:cli
sh -c 'cargo test -p statecraft-acceptance --locked --lib -- delta::tests::spec162_ 2>&1 | grep -q "test result: ok. 3 passed; 0 failed"'
cargo test -p statecraft-acceptance --locked --lib delta::
```
