---
id: "198-latest-decision-counts"
title: "An approval stops counting when the same reviewer asks for changes after it"
status: draft
implementation: pending
created: "2026-12-25"
summary: >
  Amends specs 037, 161, 170 and 190. The admission evaluator counts every
  approval it is given, also one whose reviewer asked for changes afterwards.
  The owner decided that the latest decision counts. This spec gives the shared
  evaluator that rule, in the order the scope recorded the decisions, and has
  the offline bundle reader refuse a bundle that leaves a decision out, since
  leaving out a change request would now turn a refusal into an admission.
amends:
  - "037-closed-admission-gate"
  - "161-admission-policy-v2"
  - "170-admission-policy-v3"
  - "190-delegated-bundle-reader"
depends_on:
  - "005-acceptance-and-evidence"
  - "037-closed-admission-gate"
  - "038-hosted-client"
  - "049-admission-dry-run"
  - "161-admission-policy-v2"
  - "170-admission-policy-v3"
  - "184-delegated-decision-names-delegate"
  - "190-delegated-bundle-reader"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Under every policy version an approval counts only while no change request by the same reviewer for the same revision follows it in scope order; an approval after the change request counts as any approval does and does not restore an earlier one."
    anchor: "3-1-the-rule"
  - id: "R-2"
    kind: requirement
    text: "The evaluator takes its decisions in scope order, the order of the entries that issued them; the bundle reader and the dry-run put them in that order from the bundle's entries, never from the order of its decisions member or from a stated time."
    anchor: "3-2-the-order"
  - id: "R-3"
    kind: requirement
    text: "A named change request whose claim is erased cancels every earlier approval of the revision, whoever gave it, under every policy version, and no longer fails the bundle whole or counts as none; an erased approval is read as spec 190 section 3.4 has it."
    anchor: "3-3-an-erased-change-request"
  - id: "R-4"
    kind: requirement
    text: "A bundle whose entries issue an approval or a change request about its revision that its decisions member does not name fails whole, naming the entry."
    anchor: "3-4-a-decision-left-out"
  - id: "I-1"
    kind: invariant
    text: "Where no approval is followed by a change request that cancels it, the Admission value, its serialized bytes and the policy-eval claim are those of today; no refusal code, policy member, digest or signed layout changes, and the rule never makes an approval count that did not count before."
    anchor: "3-5-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Under each policy version: an approval then a change request; the same with a later approval; two reviewers of whom one changes their mind; a change request that would not count as a decision itself, after an approval that does; a delegate's change request after the delegate's approval; two approvals with no change request between them; an approver who is the submitter and then asks for changes; an erased change request before and after an approval; a decision left out of a bundle; a decisions member in another order than the entries; and the differential test of spec 037 for inputs with no cancelled approval."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/admission.rs"
      - "crates/statecraft-envelope/src/bundle.rs"
---

# 198: The latest decision counts

## 1. Purpose

A reviewer approves a revision, then finds a fault and asks for changes. Today
the approval still counts, under every policy version, because the evaluator
looks only at approvals. The revision can be admitted against the reviewer's
last word.

The owner decided on 2026-12-25: "latest decision counts". The Statecraft
platform's spec 005 row R-15 holds the rule for the hosted cell. The cell and
the offline reader share one evaluator, which is this repository's, so the rule
is built here and the platform takes it by its pin.

## 2. Territory

This spec establishes no file. The implementing change edits
`crates/statecraft-envelope/` (the evaluator and the bundle reader) and declares
its additive `extends` edge there. A draft declares none.

## 3. Behavior

"Reviewer" is the principal the decision's claim names: for a delegated decision
the delegate (spec 184 section 3.1). Two reviewers are the same when kind and id
are equal.

### 3.1 The rule

1. An approval counts only while no change request by the same reviewer, for the
   same revision, follows it.
2. An approval given after the change request counts as any approval does. The
   earlier one does not come back with it.
3. A change request cancels under every policy version and however it was
   confirmed, also when it carries no human act, or was made under a delegation
   the policy does not count. It only takes away.
4. What makes an approval count (specs 161, 170 and 184) is unchanged, so an
   approval that would not count restores nothing.
5. A cancelled approval is no approval for any check, `approver-is-submitter`
   included.
6. Two approvals by one reviewer with no change request between them count as
   today.

Spec 037 R-2 froze every decision to the evaluator of its time. This spec
replaces it for an input in which rule 1 cancels an approval, and for no other.

### 3.2 The order

"Follows" means a later entry of the scope. The evaluator's input states that
its decisions are in that order, and the caller puts them there. The bundle
reader and `admission dry-run` take the order from the entries that issued the
decisions. The order of the bundle's `decisions` member decides nothing, and
neither does the time an attestation states.

### 3.3 An erased change request

An erased claim takes the reviewer with it, but the attestation still shows that
it was a change request about this revision. It cancels every earlier approval
of the revision, whoever gave it. An approval given afterwards counts.

This replaces two answers of today for a change request: failing the bundle
whole, and counting as none where a chain record shows it was delegated (spec
190 section 3.4). The reason given there, that a change request refuses nothing,
no longer holds. An erased approval is read as spec 190 has it: it can only
leave fewer approvals.

### 3.4 A decision left out

The reader evaluates the decisions the bundle names. Leaving one out changed at
most the count of approvals, downwards. Under section 3.1, leaving out a change
request would turn a refusal into an admission. So a bundle whose entries issue
an approval or a change request about its revision that `decisions` does not
name fails whole, and the reader names the entry. This holds with an admission
and without, and for an attestation whose claim or whose own bytes are erased:
the `attestation.issued` fact names its predicate and subject.

### 3.5 What does not change

No refusal code is added: a revision left with too few approvals is refused as
`approvals-insufficient`. `AdmissionPolicy`, its digest, the claim's shape and
every signed layout stay. Both attestations stay in the bundle and in the
report, in order.

### 3.6 An admission recorded before the rule

The rule holds for every evaluation, whenever the admission was recorded. One
that reads `admit` over a cancelled approval is then reported as diverged:
recorded `admit`, reproduced `refuse`. That fails closed. The revision's next
evaluation in the cell answers by the rule. While a cell and a reader hold
different releases they can disagree on such a revision, and neither then
reports an `admit` as reproduced.

## 4. Out of scope

- A change request that refuses by itself. It cancels approvals; the policy
  still decides how many are needed.
- Withdrawing a change request other than by a later approval.
- The local review loop's own decisions, which no `AdmissionPolicy` counts.

## 5. Resolved decisions

**2026-12-25 (owner's decision, "R-15: latest decision counts").** The three
questions the platform put with it were settled the same day by "go with all
your recommendations": scope order decides, not a clock (section 3.2); the rule
holds for every evaluation, not under a new policy version (section 3.6); and an
erased change request cancels every earlier approval of the revision (section
3.3).

## 6. Open for the owner

1. **Whether a person's own change request also cancels their delegate's
   approval.** A delegated approval counts as an approval by the person who made
   the grant (spec 184 section 3.2). By section 3.1 the person's own later change
   request leaves it standing, because the record names the delegate.
   (a) It cancels the approvals given under that person's grants too.
   (b) It does not, as drafted: only the delegate's own change request does.
   **Recommendation:** (a). Otherwise a revision can be admitted on an approval
   counted as the person's, after that person asked for changes.
   **Consequence:** (a) needs the grant to be read before a cancellation, and the
   platform's R-15 has to say the same. With (b) the person has to revoke the
   grant, or the delegate has to ask for changes. No delegated decision counts
   today, so neither changes an answer yet.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --test decision_bundle latest_decision_
cargo test -p statecraft-envelope --locked --test admission_differential
cargo test -p statecraft-envelope --locked --lib admission
```
