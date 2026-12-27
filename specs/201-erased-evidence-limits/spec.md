---
id: "201-erased-evidence-limits"
title: "What ends a refusal over erased evidence, and what the reader cannot tell"
status: approved
implementation: in-progress
created: "2026-12-27"
summary: >
  Amends spec 199, before its code is merged. Its invariant I-1 says that no rule
  there turns a refusal into an admission, but its sections 3.3 and 3.4 do so in
  two cases, as the hosted cell does; the invariant now names them. The spec is
  silent where a later erasure removed what its rules need to read, and sets no
  bound on a search that multiplies. In both the reader answers "not reproduced"
  instead of guessing.
amends:
  - "199-erased-evidence-in-the-reader"
depends_on:
  - "199-erased-evidence-in-the-reader"
extends:
  # The bundle reader. Spec 005 establishes this crate; spec 007 establishes one
  # document and no crate.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
obligations:
  - id: "I-1"
    kind: invariant
    text: "The rules of spec 199 end a refusal only where evidence that refused is erased and then replaced (its section 3.3), or where an approval that itself refused rests on an erased basis (its section 3.4)."
    anchor: "3-1-what-ends-a-refusal"
  - id: "R-1"
    kind: requirement
    text: "Where an erasure after the evaluation point removed what stated the evidence type of erased evidence, or of an artifact that may have replaced it, the admission is reported as not reproduced and the dry-run refuses the bundle."
    anchor: "3-2-what-a-later-erasure-removed"
  - id: "R-2"
    kind: requirement
    text: "Where the claim of an artifact of the revision is erased after the evaluation point, its signed attestation does not name its kept bytes, and kept bytes that no record in the bundle still names were erased before that point, the admission is reported as not reproduced and the dry-run refuses the bundle."
    anchor: "3-2-what-a-later-erasure-removed"
  - id: "R-3"
    kind: requirement
    text: "The search of spec 199 section 3.6 may stop after a fixed number of choices, no lower than 20,000 for each evaluation; the admission is then reported as not reproduced, saying that there were too many."
    anchor: "3-3-the-bound-of-the-search"
---

# What ends a refusal over erased evidence, and what the reader cannot tell

## 1. Purpose

Building spec 199 showed one sentence that its own rules contradict and two
cases that it does not answer. This spec corrects the sentence and answers the
cases, before any code of spec 199 changes an answer.

## 2. Territory

This spec establishes no file. The change that builds the reader's half of spec
199 implements it in `crates/statecraft-envelope/` and declares the additive
`extends` edge there.

## 3. Behavior

"Evaluation point", "erased evidence" and "kept bytes" are those of spec 199.

### 3.1 What ends a refusal

The last clause of spec 199's invariant I-1, "no rule here turns a refusal into
an admission", is replaced. A refusal ends by its rules in two cases only:

1. **Evidence that refused is erased, and an artifact of the same type received
   afterwards replaces it.** The failing verdicts are no longer evaluated (its
   sections 3.2 and 3.3).
2. **An approval that itself refused rests on an erased basis.** The submitter's
   own approval refuses where the policy forbids one. It counts for nothing once
   its basis is erased, so it no longer refuses either (its section 3.4).

The cell answers the same in both. Neither is hidden: the attestation and the
tombstone stay in the bundle. The rest of I-1 stands.

### 3.2 What a later erasure removed

Spec 199 section 3.1 says that an erasure after the point takes nothing from the
recorded answer, and that an evaluation that can no longer be repeated is not
reproduced. That holds in two more cases, where the erasure removed:

- what stated the type of erased evidence, or of an artifact that may have
  replaced it;
- the claim that alone named an artifact's kept bytes, while kept bytes that no
  record in the bundle still names were erased before the point. They may be
  that artifact's or another's.

Any other answer would be a guess. An honest refusal would read as diverged, or
a wrong `admit` as reproduced. An artifact whose signed attestation names its
kept bytes is not affected by the second case.

The dry-run refuses such a bundle, as it does one whose verdict cannot be read.

### 3.3 The bound of the search

Spec 199 section 3.6 tries each choice of who made the change requests that were
erased afterwards. The choices multiply with the change requests and the
reviewers. A reader may stop after a fixed number, no lower than 20,000 for each
evaluation. It then reports the admission as not reproduced and says that there
were too many.

## 4. Out of scope

- Every other rule of spec 199.
- What a cell may erase, which is the platform's.

## 5. Resolved decisions

**2026-12-27 (drafting): the sentence is corrected, not the rules.** The
platform's text and the vectors that spec 199 pins require the first case of
section 3.1. Keeping the sentence would leave a revision refused after its
evidence was replaced, where the cell admits it.

**2026-12-27 (drafting): the bound.** Cost: a revision with that many erased
change requests and reviewers reads "not reproduced" where it may be a
divergence. It never reads as an admission.

## 6. Open for the owner

Nothing is open.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --test decision_bundle erased_
```
