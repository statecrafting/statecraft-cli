---
id: "132-census-group-by-meaning"
title: "The Codex adapter's negative suite compares the process group a socket census records by what it stands for"
status: approved
implementation: complete
created: "2026-12-08"
summary: >
  Amends spec 004. Spec 096 has the supervisor take a socket census of an
  attempt's process group and return it with the supervision. The census
  names the group, whose id is the pid the kernel gave the provider. Row 7 of
  spec 004's negative suite requires records through the seam to be identical
  for the same request and the same provider behavior, and the Codex
  adapter's pass of it (spec 055) compares the whole supervisions of two
  runs. A pid is never the same in two runs, so two supervisions that each
  hold a census can never be equal. The owner decided on 2026-12-08 to
  resolve it as spec 117 resolved the same value in spec 040's suite: the
  census group is compared by meaning. This spec states which member that
  is, what comparing it by meaning requires, and that nothing else is
  admitted.
amends:
  - "004-execution-adapter"
extends:
  # The Codex adapter's pass of the negative suite, in its crate's
  # integration tests.
  - { spec: "055-codex-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-codex/" }, nature: additive }
depends_on:
  - "004-execution-adapter"
  - "055-codex-adapter"
obligations:
  - id: "R-1"
    kind: requirement
    text: "In the two supervisions the Codex adapter's pass of row 7 compares, the census member group is compared by meaning: on each side it must equal the pid that side's child reported for itself, and is then compared as the word provider-pid; a census naming any other group fails the comparison."
    anchor: "3-1-the-census-group"
  - id: "I-1"
    kind: invariant
    text: "Every other member of a census, each unread member's pid and each entry's pid included, and every other member of the supervision is compared as written; a supervision with no census is compared as written, and one with a census never equals one without; no further value joins without another owner decision."
    anchor: "3-2-what-is-still-compared-as-written"
  - id: "V-1"
    kind: verification
    text: "Two supervisions whose censuses differ only in each side's own group compare equal; a different path, state, unread member or census entry pid still differs; a census on one side only differs; a group other than the child's reported pid fails the comparison; a supervision with no census is left as written; and row 7 passes with the census taken."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter-codex/tests/negative_suite.rs"
---

# 132: The Codex suite compares the census group by what it stands for

## 1. Purpose

Spec 004 section 3.5 row 7 requires that records emitted through the seam
are identical whichever adapter implementation produced them, for the same
request and the same provider behavior. The Codex adapter runs that row
(spec 055 section 3.5) by supervising the same recorded stream through two
different children and comparing the two supervisions whole, and the two
readings whole.

Spec 096 section 3.1 has the supervisor take a socket census whenever it
ends an attempt's process group, and return it in the supervision. The
census names the group (section 3.3), and a group's id is its leader's pid,
the provider's. Measured on 2026-12-08 with spec 096's supervisor applied
to main at `5575b8e85`, the Codex row 7 failed, and the two supervisions
differed in exactly one number: `census.group`, 70108 on one side and 70126
on the other. Each census was `taken`, on the `completed` path, with no unread
member and no entry. Every other member of the supervision was equal.

A pid is never the same in two runs, so comparing its bytes is wrong by
construction. Spec 117 met the same value in spec 040's differential suite.
The owner decided on 2026-12-08: "resolve the Codex suite 7 census.group
difference with a small amending spec like 117".

## 2. Territory

This spec establishes no file. It changes the Codex adapter's pass of row 7
in `crates/statecraft-adapter-codex/tests/negative_suite.rs`, under the
`extends` edge on spec 055's `crates/statecraft-adapter-codex/`. No product
code changes: what the census records, and when, is spec 096's.

## 3. Behavior

### 3.1 The census group

One member of the supervision is admitted:

| Member | Stands for |
|---|---|
| `census.group` | the attempt's process group, whose id is the provider's pid |

Compared by meaning means, on each side on its own: the child the
supervisor spawned reports its own pid, and the census's group equals it.
The report is the child's, written by the child before it reads or writes
anything else, and is not taken from the supervision it is checked
against. Checked so, the group is compared as the word `provider-pid`. A
census whose group is not that pid, or a side whose child left no report,
fails the comparison; it is a disagreement to be read, not a pid to be
replaced.

### 3.2 What is still compared as written

Nothing else is admitted. A census's state, reason, platform and path, each
unread member, its `pid` included, and each entry, its `pid` included, are
compared as written: in the row's fixtures the child has exited and left no
member behind, so the census holds neither, and a value that has not been
measured to vary is not admitted. Every other member of the supervision
(its events, outcome, stream error, residual, stop, deadline flag and raw
stream) and the whole reading are compared as written. A supervision with
no census is compared as written, and a supervision with a census never
equals one without.

Row 7 itself stands, and so does every other adapter's pass of it. No
further value is compared by meaning without another owner decision.

## 4. Out of scope

- The census itself: what it records and when (spec 096).
- An unread member's pid, a census entry's pid, a socket's address or port,
  and any value the row's fixtures have not been measured to vary.
- Spec 040's differential suite, whose census pid is spec 117's.
- The fixture adapter's and the Claude Code adapter's passes of row 7,
  which do not compare a census.

## 5. Resolved decisions

**2026-12-08: owner decision, the census group is compared by meaning.**
Quoted in section 1. It admits one value, the census group of section 3.1,
in the Codex adapter's pass of row 7; row 7 otherwise stands.

**2026-12-08: the pid is the child's own report.** A supervision does not
carry the pid of the child it supervised apart from the census, so checking
the group against the supervision would check it against itself. Both
children of the row are `/bin/sh -c` scripts, and each writes `$$`, the pid
of the process the supervisor spawned, to a file in its workspace as its
first command. That is the same kind of evidence spec 117 section 3.1 rests
on: the provider's own report.

**2026-12-08: no unread member is admitted, unlike spec 117.** Spec 117
admits an unread member's pid because spec 040's interrupted cases record
the provider there. Row 7's children complete: the leader is reaped before
the group is asked, a group found gone is recorded with no member (spec 096
section 3.1), and the measurement in section 1 found none.

## Verification

Each line is one command. The first runs the comparison's own cases; the
second runs row 7, which records a census once spec 096's supervisor takes
one.

```verify:cli
cargo test -p statecraft-adapter-codex --locked --test negative_suite census_group_
cargo test -p statecraft-adapter-codex --locked --test negative_suite suite_7_
```
