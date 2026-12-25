---
id: "190-delegated-bundle-reader"
title: "The bundle reader reads a delegated decision's carriage as the platform's own check does: what fails a bundle whole, what counts the decision as none, and the vectors both are held to"
status: approved
implementation: in-progress
created: "2026-12-23"
summary: >
  Amends specs 170, 153 and 179. Spec 170 left to the platform how a decision
  bundle carries a delegated decision, and waited for that format. It is now
  on the platform's main branch, with a check of it and two files of vectors.
  Its text differs from spec 170 at five points. This spec takes the
  platform's answer at each, because two readers that disagree on one bundle
  give one revision two answers, and pins the vectors by commit and digest.
  Every difference refuses the decision either way, so nothing here makes a
  decision count that did not.
amends:
  - "170-admission-policy-v3"
  - "153-offline-reader-via"
  - "179-delegation-chain-root"
extends:
  # Section 2: the bundle reader and its vectors.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
depends_on:
  - "038-hosted-client"
  - "151-envelope-delegation-via"
  - "153-offline-reader-via"
  - "170-admission-policy-v3"
  - "179-delegation-chain-root"
  - "184-delegated-decision-names-delegate"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Under every pinned policy, a bundle fails whole when a statecraft/delegation-verified/v1 record among its entries is malformed, does not verify, is one of two for a decision, or names a decision the bundle does not; when it carries delegations.acts or artifacts without a delegated decision; and, with a delegated decision, when it lacks artifacts, even empty, or an object section 3.2's table says it carries."
    anchor: "3-2-what-fails-the-bundle-whole"
  - id: "R-2"
    kind: requirement
    text: "Under a pinned policy of version 3 with count_delegated_decisions true, a chain record whose decision's claim is carried fails the bundle whole unless its chain equals the decision's via.chain, its root.act is the act the decision's own grant names, its root.credential equals byte for byte the credential_id of the assertion in that act's claim, and its depth is 1."
    anchor: "3-3-the-record-against-its-grant"
  - id: "R-3"
    kind: requirement
    text: "Under a pinned policy of version 3 with count_delegated_decisions true, a named decision whose claim is erased by a tombstone an entry of the bundle records, and which a verified chain record has as its subject, counts as no decision and does not fail the bundle; a named decision whose claim is erased with no such record, or under any other pinned policy, fails the bundle whole as before."
    anchor: "3-4-an-erased-decision-claim"
  - id: "R-4"
    kind: requirement
    text: "An absent chain record, a chain record or evidence record whose claim or bytes a recorded tombstone erases, and evidence outside the bundle's entries each count the decision as none and fail nothing."
    anchor: "3-5-what-counts-the-decision-as-none"
  - id: "I-1"
    kind: invariant
    text: "A bundle with no delegated decision, no chain record, no delegations.acts and no artifacts reads as before, byte for byte in its report; no decision counts that did not count before this spec, and spec 179 section 3.2's hold on the count stays."
    anchor: "3-6-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "The platform's two vector files, copied unchanged and checked against section 3.1's digests, are read by the bundle reader under a version 3 policy with the switch on: every case the first file names agrees, every case of the second diverges for the reason it names, and in the agreeing case with an erased decision claim the decision counts as none; the same erased claim with no chain record, and under version 3 with the switch off, fails whole; and the decision-bundle suite passes unchanged."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/bundle.rs"
      - "crates/statecraft-envelope/tests/decision_bundle.rs"
---

# 190: The delegated decision's bundle reader

## 1. Purpose

Spec 170 section 3.6 says what the bundle reader supplies for a delegated
decision, and its section 3.8 leaves the layout to the platform. Platform spec
005 B-4 now fixes it, and the platform has built its own check of it. The two
texts were written apart and differ at five points:

| Point | Spec 170, or this reader today | Platform | Taken |
|---|---|---|---|
| a decision's claim, erased | fails whole | counts as none | platform's (3.4) |
| a chain record malformed, or one of two | not said | fails whole | platform's (3.2) |
| `acts` or `artifacts` with no delegated decision | ignored | fails whole | platform's (3.2) |
| an object the grant's `actRef` names, missing | "no divergence", counts as none | fails whole | platform's (3.2) |
| a chain record that contradicts the grant, or names another depth | counts as none, or not said | fails whole | platform's (3.3) |

In each the decision is refused under both texts. What differs is whether the
rest of the bundle still reads.

## 2. Territory

This spec establishes no file. The implementing change edits
`crates/statecraft-envelope/`, adds the two vector files under its `tests/`,
and declares its additive `extends` edge on spec
005-acceptance-and-evidence, which establishes that crate. A draft declares
none.

## 3. Behavior

"Chain record" is a `statecraft/delegation-verified/v1` attestation. A
"delegated decision" is one the bundle's `decisions` names whose carried claim
has `via`; an erased claim shows none. "Fails whole" is a divergence: no
answer is taken from the bundle.

### 3.1 The text and the vectors

The layout is platform spec 005 B-4 and its section 6 entries of 2026-12-22
and 2026-12-23, at platform commit
`7ed3095afa72230ec3508e051055d8d44eeafdf3`. The vectors are at that commit in
`crates/statecraft-review/tests/vectors/`:

| File | SHA-256 | Cases |
|---|---|---|
| `delegated-bundle-v1.json` | `3ef0ca39e146e7d29f0bd753610784574d5e06dbae4da078c42a28f61da4b2ba` | 6 agree |
| `delegated-bundle-v1-divergences.json` | `ed7315f4c97f27e799b8959af3cd2306d8d94c5c91e718a90f4b5d436fa89610` | 32 diverge |

They are copied unchanged. A later platform change to either is a change to
this spec, not a silent refresh.

### 3.2 What fails the bundle whole

Under every pinned policy, since each is a statement no honest cell makes:

- **The chain record.** Its claim has exactly `decision`, `chain`, `depth` and
  `root: { act, credential }`: the first two and `act` are lowercase hex text,
  `depth` an integer of at least 1, `credential` a byte string that is not
  empty. Its subject is its `decision`, which the bundle's `decisions` names.
  Its signature verifies under the pinned root set. A second record for one
  decision is found by subject, so it is seen even when one claim is erased.
- **Members with nothing to serve.** `delegations.acts` or `artifacts` in a
  bundle with no delegated decision. An act that no carried grant names.
- **A missing or altered object**, in a bundle with a delegated decision:

| Object | Must be carried because |
|---|---|
| the grant's `attestation.issued` fact, attestation, claim and act object, in `delegations.acts` | the grant fact's `actRef` names them |
| each kept host record and signature line, in `artifacts`, unless a recorded tombstone names it | its `statecraft/artifact/v1` claim names it, with its digest and length |
| `artifacts` itself, even when empty | without it a missing record cannot be told from none |

An artifact no claim names is checked against its key and otherwise ignored.
A tombstone no entry records already fails whole here, and still does.

Spec 170 section 3.6's sentence "A bundle that lacks any input is no
divergence; the decision counts as none" is replaced: a bundle that lacks
bytes a signed name in it points at fails whole; one that lacks a record
nothing in it names is section 3.5's.

A `via` on a decision that carries `branch`, or that sits inside the claim's
`extra`, fails whole, as spec 153 already has it.

### 3.3 The record against its grant

Under version 3 with `count_delegated_decisions` true, where a decision's
`via` is read at all, its chain record is compared with what the same bundle
carries:

| Member | Must equal |
|---|---|
| `chain` | the decision's `via.chain` |
| `root.act` | the `actRef.act` of the carried grant fact that `via.delegation` names |
| `root.credential` | the `assertion.credential_id` in that act's carried claim, byte for byte |
| `depth` | 1 |

Any difference fails whole: the bundle then holds two signed statements that
cannot both be true. Without this a reader could check an owner's key against
`root` while the decision was made under another grant. A grant confirmed at
`idp` assurance has no assertion, so a chain record for it fails whole; with
no chain record its decision counts as none, as spec 170 section 3.3 says.

Condition 4 of spec 170 section 3.3 read "a deeper chain counts as none". It
fails whole instead.

### 3.4 An erased decision claim

Today a named decision whose claim is erased fails the bundle whole. Under
version 3 with the switch on, one kind no longer does: where a verified chain
record has that decision as its subject, the decision was delegated, and it
counts as none. The rest of the bundle is read. The record's `chain`, `root`
and `depth` are then compared with nothing.

An erased claim with no such record still fails whole. It may be a person's
own decision, and nothing here changes how those are read. This departs from
the platform's spec 005 B-4 on purpose: there a decision with no such record
"is no failed bundle", and the platform's check passes one that also has no
`acts` and no `artifacts`. The decision counts under neither reading, but here
the bundle's other decisions are refused with it. No vector covers the case.

Counting it as none cannot admit anything. Only an approval adds to a count,
and a change request refuses nothing in any policy version, so losing either
can only leave fewer approvals.

### 3.5 What counts the decision as none

Nothing signed in the bundle says these should be there, so their absence
fails nothing, and the decision counts as none:

- no chain record for the decision;
- a chain record, or an evidence record, whose claim or kept bytes a recorded
  tombstone erases;
- evidence committed to the scope before `revision.registered`, which lies
  outside the bundle's entries.

### 3.6 What does not change

Every condition of spec 170 section 3.3, as draft 184 amends them, and its
section 3.4. A `via` on a decision under any other pinned policy still fails
whole. Section 3.1 pins the form spec 179 section 3.2 waits for, but does not
lift its hold: no delegated decision counts until the owner key set is read
from the governance profile and spec 184 is built.

## 4. Out of scope

- The platform's writer, which still refuses `via` on a decision.
- How a credential id selects a member of the owner key set (spec 179).
- `hosted decision`'s display of a delegated decision (spec 170 section 5).

## 5. Resolved decisions

**2026-12-23 (owner's decision): an erased decision claim with no chain record
fails whole, as today (item 128, "all as recommended").** Former section 6
item 2: this draft keeps its stricter bundle rule as a deliberate departure
from the platform's check, stated in section 3.4 and tested. A missing record
means the reader cannot tell a delegated decision from a person's.

**2026-12-24 (owner's decision, "1 as recommended"): this reader takes the
platform's answer at the five points of section 1.** Former section 6 item 1.
Cost: one malformed chain record makes the whole bundle unreadable, a person's
own approvals in it included, until the cell serves a correct one.

**2026-12-25 (implementation): what section 3 leaves to the reader.**

- A member is carried when it is present and not `null`, so an empty
  `artifacts` or `delegations.acts` in a bundle with no delegated decision
  fails whole too.
- Every carried grant's act is checked in a bundle with a delegated decision,
  the registration's included. The attestation in it verifies under the pinned
  root set in the `platform` scope, and its `attestation.issued` fact is an
  entry of the carried run.
- The kept bytes are those of claims whose `reference.evidence_type` is
  `statecraft-cli/run-record` or `statecraft-cli/host-signature`, as platform
  spec 005 B-4 names them. Such a claim written under a `construction` other
  than `file-bytes-sha256` fails whole: its digest cannot be checked.
- An erased decision is left out of the decisions and listed by its id in
  `Verification::erased_decisions`.
- `admission dry-run` reads a bundle without a pinned root set, so it verifies
  no chain record. It refuses a `via` on a decision under every policy, as
  spec 153 has it.
- The vectors open their `platform` scope with a stand-in for the issuer's
  `identity.created` fact, which names no key, and carry only its hash. The test
  pins the vectors' issuer under that hash. The reader's own rule for the first
  entry of the scope is unchanged.

## 6. Open for the owner

Nothing is open. Item 1 is answered in section 5 and kept as written.

1. **Whether this reader takes the platform's answer at the five points of
   section 1.** (a) Yes, as drafted. (b) Keep spec 170's text and ask the
   platform to change its own.
   Recommendation: (a). The platform's text is on its main branch with a
   check and vectors, both answers refuse the decision, and one shared set of
   vectors then shows that the two readers agree.
   Consequence of (a): one malformed chain record makes the whole bundle
   unreadable, so a person's own approvals in it cannot be verified offline
   until the cell serves a correct bundle.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --test decision_bundle
cargo test -p statecraft-envelope --locked --test admission_policy_v3
```
