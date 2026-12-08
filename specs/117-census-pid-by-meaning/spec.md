---
id: "117-census-pid-by-meaning"
title: "The differential suite compares the process id a socket census records by what it stands for"
status: approved
implementation: complete
created: "2026-12-07"
summary: >
  Amends spec 040. Spec 096 has the supervisor take a socket census of an
  attempt's process group and append it to the run record. The census names
  the group, whose id is the pid the kernel gave the provider, and names the
  provider again when it exited before its sockets were read. Spec 040's
  differential suite compares the run record a verb writes with the one its
  typed operation writes byte for byte, admitting five values compared by
  meaning and no sixth without an owner decision. A pid is never the same in
  two runs, so the two records can never agree byte for byte, and because the
  record is hash-linked, neither can any hash after the census. The owner
  decided on 2026-12-07 to admit the census pid as a sixth value compared by
  meaning. This spec states which members of the record that is, what
  comparing them by meaning requires, and what the hashes that cover them are
  compared as.
amends:
  - "040-application-operations"
extends:
  # The differential suite's comparison, in the CLI crate's integration tests.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "040-application-operations"
obligations:
  - id: "R-1"
    kind: requirement
    text: "In a run record entry of kind evidence and subject socket-census, the members detail.group and each detail.unread[].pid are compared by meaning: on each side, each must equal the pid that side's launch record names for the entry's run and attempt, and is then compared as the word provider-pid; a census naming any other pid in those members fails the comparison."
    anchor: "3-1-the-census-pid"
  - id: "R-2"
    kind: requirement
    text: "A run record holding a census is verified as written on its own side, and hashing it again through the product's append with nothing replaced must give back its bytes exactly; only then is it hashed again over its records with the census pid replaced, and the two sides' results are compared byte for byte."
    anchor: "3-2-the-hashes-that-cover-it"
  - id: "I-1"
    kind: invariant
    text: "Every other member of a census, a census entry's pid included, every other record and every other byte is compared as written; a run record with no census is compared as written; the five values spec 040 admits are compared as before, and no further value joins without another owner decision."
    anchor: "3-3-what-is-still-compared-as-written"
  - id: "V-1"
    kind: verification
    text: "Two run records whose censuses differ only in each side's provider pid compare equal, hashes and later records included; a different path or a different census entry pid still differs; a group or an unread pid other than the provider's, and a record that does not verify as written, fail the comparison; a record with no census is left as written; and the launching cases of spec 040 pass with the census recorded."
    anchor: "verification"
    inputs:
      - "crates/statecraft-cli/tests/application_equivalence/launch.rs"
---

# 117: The differential suite compares the census pid by what it stands for

## 1. Purpose

Spec 040 section 3.2 compares a verb with its typed operation by the full
envelope and the ordered records each appends, chain linkage included. Its
2026-10-18 entry, ratified on 2026-10-21, admits five values neither side
chooses, each compared by what it stands for after a check on its own side,
and closes the list: no sixth value joins it without another owner decision.

Spec 096 section 3.3 appends a `socket-census` evidence record before each
attempt's outcome. Its detail names the process group, and a group's id is
its leader's pid, the provider's; and where the provider exited between the
member listing and the read of its sockets, it names the provider again as an
unread member (section 3.2). Measured on 2026-12-07 with spec 096's code on
main, four of spec 040's launching cases differed in exactly these numbers:
a completed run, a failed and an interrupted run, a trial and its repeat, and
a trial with incomplete startup evidence. The record is hash-linked, so the
census record's hash and every later record's hashes differed with them. Every
other byte agreed.

A pid is never the same in two runs, so comparing its bytes is wrong by
construction. The owner decided on 2026-12-07: "Amend 040 to admit the census
pid as a value compared by meaning."

## 2. Territory

This spec establishes no file. It changes the differential suite in
`crates/statecraft-cli/tests/application_equivalence/launch.rs`, under the
`extends` edge on spec 006's `crates/statecraft-cli/`, the edge spec 040's
suite lives under. No product code changes: what the census records, and
where, is spec 096's.

## 3. Behavior

### 3.1 The census pid

In the target's run record, an entry whose payload has kind `evidence` and
subject `socket-census` is a census. Two of its members are admitted:

| Member | Stands for |
|---|---|
| `detail.group` | the attempt's process group, whose id is the provider's pid |
| `detail.unread[].pid`, each | a member that could not be read; here, the provider |

Compared by meaning means, on each side on its own: the census's run and
attempt name an attempt that side's launch record (`launched.json`) names,
and each admitted member equals the pid that launch record names. That is the
pid spec 040's first value already checks against the fake provider's own
report. Checked so, each admitted member is compared as the word
`provider-pid`. A census whose group, or any of whose unread members, is not
that pid fails the comparison; it is a disagreement to be read, not a pid to
be replaced.

### 3.2 The hashes that cover it

The run record is hash-linked, so a census pid is covered by the census
record's hash and by every hash after it. Before anything in a run record
holding a census is read, the record is verified as written, on its own side,
by the product's own read of the chain. It is then hashed again through the
product's own append with nothing replaced, and that must give back its bytes
exactly; so the hashes computed afresh cover what the written ones covered,
and nothing else. Only then is it hashed again with the census pid replaced as
section 3.1 says, and the two sides' results are compared byte for byte:
every record's id, timestamp, payload and both hashes.

### 3.3 What is still compared as written

Nothing else is admitted. A census's state, reason, platform, path, each
unread member's reason, and every census entry, its `pid` included, are
compared as written: in spec 040's fixtures the provider leaves no member
behind, so no entry exists to measure, and an entry's pid is not admitted
without that evidence. A run record with no census, and every file other than
the target's run record, is compared as before. The five values spec 040
admits are compared as they were, and spec 040's rule stands for any other
value: none joins without another owner decision.

## 4. Out of scope

- The census itself: what it records and when (spec 096).
- A census entry's pid, a socket's address or port, and any value spec 040's
  fixtures have not been measured to vary.
- Any change to the product's records, their order or their hashes.

## 5. Resolved decisions

**2026-12-07: owner decision, the census pid is compared by meaning.** Quoted
in section 1. It amends spec 040's 2026-10-21 entry by one value, the census
pid of section 3.1; that entry's closing rule otherwise stands.

**2026-12-07: the hashes are recomputed through the product's append.** The
CLI crate's tests do not depend on the ledger crate, so the record is hashed
again through `statecraft_run::record::Chain`, the append the product writes
with, rather than by a second implementation of the hash. The round trip with
nothing replaced (section 3.2) is what shows that append reproduces the
written bytes.

## Verification

Each line is one command. The first runs the comparison's own cases; the
second runs spec 040's whole differential suite, whose launching cases record
a census once spec 096 is built.

```verify:cli
cargo test -p statecraft-cli --locked --test application_equivalence census_pid_
cargo test -p statecraft-cli --locked --test application_equivalence
```
