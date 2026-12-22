---
id: "179-delegation-chain-root"
title: "A delegated decision's chain is rooted in the owner's passkey credential, checked against the owner key set the repository's governance profile pins, not against the offline root set"
status: approved
implementation: pending
created: "2026-12-22"
summary: >
  Amends spec 170. Its R-3 and section 3.3 condition 4 root a delegation
  chain in an owner root of the offline root set of spec 035. Platform spec
  021 O-8 pins the owner's credential keys elsewhere: in the owner key set
  of the repository's governance profile, which is where the chain the
  platform records is rooted. This spec reads the root against that set.
  Every other condition of spec 170 is unchanged, and until the platform's
  record of the root is on its main branch no delegated decision counts.
amends:
  - "170-admission-policy-v3"
extends:
  # Section 2: the owner key set and the root check in the evaluator.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
depends_on:
  - "035-offline-issuer-contract"
  - "141-owner-signers-required"
  - "170-admission-policy-v3"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Spec 170 section 3.3 condition 4 is read as: the decision carries the chain verification the platform recorded, and the root it names is the passkey credential of an owner whose public key is in the owner key set the repository's governance profile pins, at depth 1; an issuer, host or commit-signing key, or a key the bundle or the cell supplies, is never a root. Where R-3 and section 3.5 of spec 170 name an owner root of the pinned root set, they are read with this set."
    anchor: "3-1-what-the-root-is-checked-against"
  - id: "R-2"
    kind: requirement
    text: "The owner key set reaches the evaluator as a typed input its caller read from the governance profile at the base the candidate is judged against, never from the candidate, the bundle or the cell; with no set, an empty set, a root that names no member, or a root that cannot be read, the decision counts as none and the condition reported is the chain's."
    anchor: "3-2-where-the-set-comes-from"
  - id: "I-1"
    kind: invariant
    text: "The offline root set keeps every use spec 170 gives it other than the chain's root: an evidence record's host key is still checked against a version 3 root set, and an issuer's signature against the pinned root set. The envelope gains no file, clock, entropy or network access and no chain verifier."
    anchor: "3-3-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "With every other condition of spec 170 met, a decision whose recorded root is a member of the owner key set is counted, and is counted as none when the set is absent or empty, when the root is no member, when it is an owner root of the offline root set and no member, and when it is an issuer, host or commit-signing key."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/admission.rs"
---

# 179: The delegation chain's root is the owner's passkey credential

## 1. Purpose

Spec 170 counts a delegated decision only when its chain is rooted in "the
owner's pinned key set", and section 3.3 condition 4 says which set: an owner
root of the offline root set (spec 035 section 3.6). Platform spec 021 O-8
decided differently where the owner's credential keys are pinned: "an owner
key set in the repository's governance profile", where
`governance.owner_signers` lives. The chain the platform records starts at the
passkey credential that confirmed the grant, which is no key of the offline
set, so under spec 170 as written no delegated decision could ever count. The
build says so: its root check refuses every one, `root-check-not-built`.

## 2. Territory

This spec establishes no file. The implementing change edits the evaluator in
`crates/statecraft-envelope/` and its caller, declaring the additive `extends`
edges spec 170 section 2 names.

## 3. Behavior

### 3.1 What the root is checked against

Condition 4 of spec 170 section 3.3 is read as follows. The decision carries
the chain verification the platform recorded (spec 170 section 3.5). The root
it names is a passkey credential, the one whose assertion confirmed the
grant, and that credential's public key is a member of the owner key set the
repository's governance profile pins. The chain's depth is 1.

An issuer, host or commit-signing key is never a root. A key the bundle or
the cell supplies is never taken as pinned: the record says which credential
the chain starts at, and the pinned set alone says whether that credential is
the owner's.

### 3.2 Where the set comes from

The evaluator stays pure, so its caller reads the set and passes it in. The
caller reads it from the governance profile at the base the candidate is
judged against, as `ci-gate` reads `governance.owner_signers`: a candidate
that edits the set does not judge itself by its own edit.

The platform's record names the root by credential. How that name selects a
member of the set follows the form the platform's record has once it is on the
platform's main branch, and the implementing change pins it by the merge
commit and digest. Until then the root cannot be read, and the decision counts
as none.

### 3.3 What does not change

Conditions 1 to 3 and 5 to 7 of spec 170 section 3.3, the passkey-only rule
for the grant's own act, section 3.4's evidence and the root sets its
signatures are checked against, the self-approval rule, and versions 1 and 2.

## 4. Out of scope

- The platform's record of the chain verification and its vector.
- Adding or rotating a key of the owner key set, which platform spec 021
  makes a floor act.

## 5. Resolved decisions

**2026-12-22 (owner's decision): the governance profile's key set is the
root.** The passkey in the governance profile is the chain's root, and spec
170 is amended to read the root against platform 021 O-8's key set. This entry
records that decision. It is not the ratification, which is the owner's own
signed act on the pull request.

**2026-12-22 (implementation): the root check, built; the count, held.**
`check_chain_root` reads the root against an `OwnerKeySet`, which reaches the
evaluator as `DelegatedEvidence.owner_keys` and defaults to none. Its members
are public keys as COSE_Key bytes, the form a human-act record's credential
already has here, compared byte for byte: a credential id alone matches
nothing, and another encoding of a pinned key is no member. The recorded root
is typed: a passkey credential, a key of another role, or unread. A key of
another role is refused before membership is asked, because
`governance.owner_signers` admits plain SSH keys, which are no passkey. The
chain's reasons are `no-owner-key-set`, `owner-key-set-empty`, `root-unread`,
`root-not-passkey` and `root-not-owner-key`, checked after every other
condition as `root-check-not-built` was. A root that passes is still refused,
`root-record-not-pinned`, whatever a caller supplies, until the platform's
record is pinned (section 3.2). V-1's counted case therefore waits: its test
now shows the member root passing the check and the decision held. Also
waiting are the reading of the record, and the caller that reads the set from
the profile: neither the parameter that holds an owner's passkey key nor its
encoding there is settled.

## 6. Open for the owner

1. **Whether the offline root anchors the key set.**
   (a) The offline root signs the owner key set, so trust runs from the root
   to the key set to the grant, and a set with no such signature roots no
   chain. (b) The set's place in the governance profile at the base, which
   only an owner-signed change can edit, is enough.
   The owner's decision approved (a) as a direction, but platform 021 O-8
   does not say it, and no signed form of the set exists. The platform
   carries the same item.
   Recommendation: (a), specified once with the platform.
   Consequence: until it is specified this spec requires only (b), and a
   later spec adds the root's signature as a further condition, which can
   only make fewer decisions count.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --test admission_policy_v3
```
