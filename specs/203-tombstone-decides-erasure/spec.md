---
id: "203-tombstone-decides-erasure"
title: "A recorded tombstone decides what is erased"
status: approved
implementation: in-progress
created: "2026-12-28"
summary: >
  Amends spec 199. The bundle reader takes an object as erased when the entries
  record a tombstone for it and no later entry records the object again. The
  bytes a bundle carries do not decide it.
amends:
  - "199-erased-evidence-in-the-reader"
depends_on:
  - "199-erased-evidence-in-the-reader"
  - "201-erased-evidence-limits"
extends:
  # The bundle reader. Spec 005 establishes this crate; spec 007 establishes one
  # document and no crate.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  # The tests of the two commands that read a bundle.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "An object that a recorded tombstone names is erased for the bundle reader, whether or not the bundle carries its bytes, unless an entry after its last recorded tombstone records the object again."
    anchor: "3-1-what-is-erased"
  - id: "R-2"
    kind: requirement
    text: "A bundle whose entries record a tombstone for one entry's payload alone is a divergence that names the entry, whether or not the bundle carries the bytes."
    anchor: "3-2-a-tombstone-for-one-payload"
---

# A recorded tombstone decides what is erased

## 1. Purpose

Spec 199 judges an admission by what was erased when it was recorded. This spec
says what the reader takes as erased.

## 2. Territory

This spec establishes no file. It changes the bundle reader in
`crates/statecraft-envelope/`, which spec 005 establishes, and adds tests of the
two commands in `crates/statecraft-cli/`, which spec 006 establishes, each
through the additive `extends` edge.

## 3. Behavior

### 3.1 What is erased

An object that a recorded tombstone names is erased. The entries decide this,
and not the bytes a bundle carries: an object carried although it is erased is
checked against its identifier and is otherwise not read. The same holds for
kept bytes in `artifacts`.

The same content has the same identifier. So an entry can record an erased
object again: as its payload, as the attestation it issues, or as that
attestation's claim or kept bytes. When such an entry comes after the last
entry that records the object's tombstone, the object is not erased, and its
bytes are read where the bundle carries them. Only records that are not erased
themselves count for this.

`hosted decision` and `admission dry-run` both read bundles this way.

### 3.2 A tombstone for one payload

A tombstone may name the payload of one entry instead of an object. The reader
follows no such tombstone. A bundle that records one for an entry it holds is a
divergence that names the entry.

## 4. Out of scope

- What the hosted cell erases, and what it puts into a bundle.

## 5. Resolved decisions

None yet.

## 6. Verification

```verify:cli
cargo test -p statecraft-envelope --locked --test decision_bundle erased
cargo test -p statecraft-cli --locked --test admission_dry_run
cargo test -p statecraft-cli --locked --test hosted hosted_decision
```
