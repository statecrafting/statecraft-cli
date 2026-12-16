---
id: "161-admission-policy-v2"
title: "AdmissionPolicy version 2 in the shared envelope: the submitting party with an optional delegation, a decision counted only as a strong human act bound to the submission, and delegator_may_approve, as the platform's spec 017 approved them"
status: approved
implementation: complete
created: "2026-12-14"
summary: >
  Amends spec 005. The platform's spec 017 (statecraft a08d4b5, #180),
  approved with its open items settled by the owner on 2026-12-14, amends
  its spec 004 B-10 with AdmissionPolicy version 2, and its B-4 is built
  only after this repository amends its 005 and the platform's envelope pin
  moves to it, because spec 004 B-12 requires the evaluator to be the one
  pure code in this repository's envelope crate. Version 2 is every version 1
  member plus delegator_may_approve, false by default, with policy_version 2.
  A version 1 policy is evaluated as version 2 with delegator_may_approve
  false, and a reader that knows only version 1 refuses version 2. The
  evaluator takes the submitting party as a sub and an optional delegation;
  under version 2 it counts a decision only when it is a passkey or idp human
  act bound by digest to the revision.registered record being evaluated, and
  it decides self-approval by 017's truth table. Every value written today
  serializes and evaluates as before. Nothing here admits a delegated
  submission on the platform, which stays blocked there.
amends:
  - "005-acceptance-and-evidence"
extends:
  # Section 2: the policy member and version reading, the evaluator's
  # submitting party and decision binding, and the bundle reader's human
  # acts in the envelope; the dry-run's call of the changed evaluator input.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "005-acceptance-and-evidence"
  - "037-closed-admission-gate"
  - "038-hosted-client"
  - "049-admission-dry-run"
  - "151-envelope-delegation-via"
obligations:
  - id: "R-1"
    kind: requirement
    text: "AdmissionPolicy keeps every member it has and gains delegator_may_approve, a bool defaulting to false and skipped at its default; a version 2 policy carries policy_version 2; a policy this product or the platform writes today serializes byte for byte as before and its digest is unchanged."
    anchor: "3-1-the-policy-type"
  - id: "R-2"
    kind: requirement
    text: "A policy whose policy_version is absent or 1 is evaluated as version 2 with delegator_may_approve false; a policy whose policy_version is 2 is evaluated as version 2; a policy naming any other version is refused when read, with a validation error naming the version, and is never evaluated."
    anchor: "3-2-reading-a-version"
  - id: "R-3"
    kind: requirement
    text: "The evaluator's input names the submitting party as a sub and an optional delegation, and the digest of the revision.registered record being evaluated; under a version 1 policy the delegation and the digest change no check, so every version 1 evaluation returns the same admission, reasons, trace and policy-eval claim as before this spec."
    anchor: "3-3-the-submitting-party"
  - id: "R-4"
    kind: requirement
    text: "Under a version 2 policy a decision is counted, by every check that counts decisions, only when it is a spec 009 human act of assurance passkey or idp whose review.decide subject carries submission equal to the digest of the revision.registered record being evaluated, and it carries no delegation; a decision of assurance session or of no recorded assurance, a decision without submission or naming another record, and a decision carrying a delegation are each counted as no decision."
    anchor: "3-4-which-decision-counts"
  - id: "R-5"
    kind: requirement
    text: "Under a version 2 policy, where an approver's sub is the submitting sub, the result follows 017's truth table: a direct submission with approver_may_not_be_submitter true is refused approver-is-submitter whatever delegator_may_approve says; a delegated submission with approver_may_not_be_submitter true is refused approver-is-submitter when delegator_may_approve is false and admitted by that check, its approval counted, when it is true; with approver_may_not_be_submitter false delegator_may_approve is inert."
    anchor: "3-5-the-truth-table"
  - id: "I-1"
    kind: invariant
    text: "The evaluator stays pure and deterministic: it verifies no passkey assertion, id token or delegation chain, reads the assurance, the submission digest and the delegation as typed input, and gains no new dependency; hash-pinning and the statecraft/policy-eval/v1 claim are unchanged; nothing in this spec admits a delegated submission on the platform."
    anchor: "3-6-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Envelope tests show a policy written today serializing and digesting unchanged; an absent and a 1 policy_version evaluated as version 2 with delegator_may_approve false; a version 3 policy refused when read; the four rows of the truth table; a session act, an act without submission, an act bound to another record's digest and a decision carrying a delegation each counted as no decision; and the compatibility, vector and differential suites passing unchanged."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/admission.rs"
      - "crates/statecraft-envelope/src/dimensions.rs"
---

# 161: AdmissionPolicy version 2 in the shared envelope

## 1. Purpose

The platform's spec 017 (statecraft `a08d4b5`, #180) carries design 12,
agent delegation, into its spec 004. Its B-4 amends 004 B-10 with
`AdmissionPolicy` version 2: a policy that compares how a submission was made,
directly by a person or under a delegation that person rooted, and counts as a
decision only a strong human act bound to the exact submission it decides.

`AdmissionPolicy` and `admission::evaluate` are defined once, in this
repository's `statecraft-envelope` (spec 005 section 3.11), and the platform's
spec 004 B-12 requires its evaluator to be that same pure code. 017 section
3.4 therefore says B-4 is built on the platform only after this repository
amends its 005 for version 2 and the platform's envelope pin moves to it.
This spec is that amendment. It follows 017's B-4, B-6 and section 3.4 as
approved; where this crate's existing shape forces a spelling or a placement
017 does not fix, section 6 asks.

## 2. Territory

This spec establishes no file. The implementing change edits
`crates/statecraft-envelope/` (`dimensions.rs` for the policy type,
`admission.rs` for the evaluator, `bundle.rs` where the decision bundle
supplies the evaluator's inputs) and declares its additive `extends` edge on
that crate, as every spec that has changed the evaluator has; a draft
declares none. If section 6 question 4 is answered so that `admission
dry-run` or `hosted decision` render a new member, the same change extends
`crates/statecraft-cli/` too.

## 3. Behavior

### 3.1 The policy type

Version 2 is not a second type. `AdmissionPolicy` keeps every member it has,
including those this product added beyond the platform's B-10 list
(`require_issuer_trust`, `refuse_on_prescreen_findings`), and gains one:

| Member | Type | Default | On the wire |
|---|---|---|---|
| `delegator_may_approve` | `bool` | `false` | skipped at its default |

A version 2 policy carries `policy_version: 2`. The type's members are spelled
in snake case on the wire (it is listed in the naming exemption of
`tests/support/json_naming.rs`), so 017's `delegatorMayApprove` and
`policyVersion` are this type's `delegator_may_approve` and `policy_version`,
exactly as 004 B-10's `minApprovals` is `min_approvals` here. Section 6
question 2 asks the owner to confirm it.

The rule of section 3.11 holds: the member is additive. Every policy written
today has no `delegator_may_approve`, serializes byte for byte as before, and
keeps the digest it is pinned by.

### 3.2 Reading a version

| `policy_version` | Read as |
|---|---|
| absent | version 1 |
| `1` | version 1 |
| `2` | version 2 |
| any other | refused when read, with a validation error naming the version; never evaluated |

A version 1 policy is evaluated as version 2 with `delegator_may_approve:
false` (017 B-4). The evaluator has one path; the version decides only which
inputs it reads (sections 3.3 and 3.4).

A reader that knows only version 1 must refuse a version 2 policy rather than
evaluate it (017 B-4). The readers already built cannot: today the type reads
`policy_version` as any number and ignores an unknown member, so a reader
built before this spec would read a version 2 policy as version 1. A reader
built from this spec refuses every version it does not know, so the next
version is refused by it; section 6 question 3 asks what follows for the
readers already shipped.

### 3.3 The submitting party

The evaluator's input names the submitting party as `{ sub, delegation? }`
(017 B-4): the principal who submitted, and, for a submission made under a
delegation, that delegation. The delegation is the one spec 151's `via`
names on the registration; this spec takes its identifier from there and
defines no second shape. The input also carries the digest of the
`revision.registered` record being evaluated: that is the record a decision
must be bound to (section 3.4).

Under version 1 neither the delegation nor the digest changes any check. A
version 1 evaluation returns the same admission, reasons, trace and
`statecraft/policy-eval/v1` claim as before this spec, which the existing
compatibility and differential suites hold.

### 3.4 Which decision counts

Under version 2 a decision is counted, by `approver-is-submitter`,
`approval-count` and any other check that counts decisions, only when all
three hold:

1. it is a spec 009 human act whose assurance is `passkey` or `idp`, never
   `session`;
2. its `review.decide` subject carries `submission` (017 B-6), and that equals
   the digest of the `revision.registered` record being evaluated;
3. it carries no delegation: nothing submitted under a delegation is a
   decision under any policy version (017 B-5).

Any other decision is counted as no decision. It refuses nothing by itself;
it is absent from the count, so a policy that needs it refuses with the code
it refuses with today when an approval is missing.

Under version 1 `submission` is absent (017 B-6) and decisions are counted
as today. The platform refuses a version 2 `review.decide` act without
`submission`, or naming a record that is not that revision's registration
(017 B-6); this evaluator does not rely on that refusal and counts such a
decision as none.

**Moving to version 2 needs nothing more here.** The move is forward-only and
opt-in per repository, and a decision in force on a revision open at the move
counts only once made again under version 2 (017 B-4). A decision made before
the move has no `submission`, so rule 2 already counts it as none. The
evaluator has no grandfathering input, and none is added.

### 3.5 The truth table

Where an approver's `sub` is the submitting `sub`, under version 2, as 017
section 3.4 tables it:

| Submission | `approver_may_not_be_submitter` | `delegator_may_approve` | Result |
|---|---|---|---|
| direct | `true` | either | refused `approver-is-submitter` |
| delegated | `true` | `false` | refused `approver-is-submitter` |
| delegated | `true` | `true` | passes that check, and the approval counts toward `min_approvals` |
| either | `false` | either (inert) | passes that check |

`delegator_may_approve` never relaxes a direct submission. Whether a
repository sets it `true` is a policy change under the platform's spec 004
B-13, never a default (017 B-5); this crate's defaults keep it `false`.

### 3.6 What does not change

- The evaluator stays pure and deterministic. It verifies no passkey
  assertion, no id token and no delegation chain; it reads the assurance,
  the submission digest and the delegation as typed input. The envelope
  gains no dependency (spec 151 already keeps any delegation-token library
  out of it).
- Hash-pinning, and the `statecraft/policy-eval/v1` attestation of every
  evaluation (004 B-10, B-12), are unchanged.
- Nothing here admits a delegated submission on the platform. Until G-09's
  later acceptance contract is ratified the platform refuses every request
  that presents a delegation (017 B-3); this spec changes only what the
  shared evaluator answers when one is put to it.

## 4. Out of scope

- The platform's side of 017: principal kinds, the delegation as a caller,
  the non-human block, the `review.decide` act's own refusal, and the
  repository policy change that moves a repository to version 2. Those are
  the platform's to build.
- The `via` member and `PrincipalKind::Runner` (spec 151); where `via` sits
  on the `policy-eval` claim (spec 151 section 6 question 2).
- The offline reader's reading of `via` (spec 038's amendment, spec 153).
- Moving the platform's envelope pin, which is a change in that repository.

## 5. Resolved decisions

- 2026-12-14, the basis of this spec: the owner adopted platform 017's
  answers as written (statecraft `a08d4b5`, PR #180). This spec carries 017
  B-4, B-5 and B-6 and section 3.4 into the shared evaluator as written; it
  does not decide this spec's own open items, which are section 6.

**2026-12-14 (owner's decision): ratified with every section 6
recommendation.** Former items 1 to 7:

1. Where version 2 lives: the existing `AdmissionPolicy` with one added member and one evaluator that reads `policy_version`; every policy written today keeps its bytes and digest.
2. The wire spelling: `delegator_may_approve` and `policy_version`, in the type's snake case, as 004 B-10's names map here; the platform confirmed the mapping on 2026-12-14.
3. Readers already shipped: the platform moves no repository to version 2 until its pin and the CLI release that reads its bundles carry this spec, and this crate refuses every unknown version from now on.
4. How assurance and submission reach the evaluator: `Decision` gains a typed assurance, an optional submission digest and an optional delegation, filled by `bundle::admission_inputs` from the human-act records; a bundle without them evaluates under version 2 with no counted decision.
5. A version 1 policy carrying `delegator_may_approve: true`: refused when read, as a malformed policy.
6. How an unknown version is refused: a validation error when the policy is read; no new `RefusalCode`, and no `policy-eval` claim for a policy never evaluated.
7. Order against spec 151: ratified and built after 151, so the delegation has one definition.

**2026-12-16, the build: choices the spec left open.**

- The evaluator's submitting party is spec 151's `Submitter` (`{ principal, via? }`), the type the `policy-eval` claim already carries, so `{ sub, delegation? }` has one shape; `AdmissionInput` gains `registration`, the record digest, required. The approver is compared with the submitter by whole principal, as before, so version 1 is unchanged.
- Reading refuses through `AdmissionPolicy::version`, which serde runs on every read (`try_from`); a value built in code that it refuses makes `evaluate` panic rather than evaluate it, and `bundle::verify` reports it as not reproduced.
- One path: the version selects which decisions count; `delegator_may_approve` lifts both the `approver-is-submitter` refusal and the submitter's exclusion from `approval-count` only for a delegated submission under version 2.
- The bundle reader finds a decision's act through its claim's `extra.act` (`{ act, attestation }`, hex, platform 009 section 3.7), and accepts it only as a `statecraft/human-act/v1` attestation about that `ActId`, whose act bytes hash to it and are a `review.decide` act by the reviewer with the decision's word; `submission` is read as a hex digest, like the subject's other digests. Anything else is no act, never a divergence, so a version 1 reading is unchanged. The registration digest is the bundle's revision id, which the reader already checks is the hash of the `revision.registered` fact.
- A decision's delegation is a `via` member on its claim, read as spec 151 reads one; no record writes one today, and a malformed one, like a malformed registration `via`, is a divergence.

## 6. Open for the owner

1. **Where version 2 lives.** Closed by the owner on 2026-12-14 (section 5). Recommendation: the existing `AdmissionPolicy`
   with one added member and one evaluator that reads `policy_version`, not a
   second type or an enum of versions; consequence: every policy written
   today keeps its bytes and digest, and the platform's pin move changes
   only the input type of `evaluate`, whose submitter becomes `{ sub,
   delegation? }` and gains the registration digest.
2. **The wire spelling.** Closed by the owner on 2026-12-14 (section 5). Recommendation: `delegator_may_approve`, in the
   type's existing snake case; consequence: 017's camel-case names map to
   this type as 004 B-10's always have, and the naming exemption needs no
   new entry.
3. **Readers already shipped.** Closed by the owner on 2026-12-14 (section 5). A reader built before this spec reads a
   version 2 policy as version 1 (section 3.2). Recommendation: the platform
   moves no repository to version 2 until its pin, and the CLI release that
   reads that repository's bundles, carry this spec, and this crate refuses
   every unknown version from now on; consequence: the refusal 017 B-4
   requires holds for every reader built from this spec, and for older
   readers it is held by the order of the move rather than by the reader.
4. **How a decision's assurance and submission reach the evaluator.**
   Closed by the owner on 2026-12-14 (section 5).
   Recommendation: the envelope's `Decision` gains a typed assurance, an
   optional submission digest and an optional delegation, filled by the
   decision-bundle reader (`bundle::admission_inputs`) from the human-act
   record each decision names; `admission dry-run` and `hosted decision`
   need nothing beyond the envelope and render the result as today;
   consequence: a bundle without human-act records evaluates under version
   2 with no counted decision, failing closed, and the CLI's own reader
   gains no member of its own.
5. **A version 1 policy carrying `delegator_may_approve: true`.**
   Closed by the owner on 2026-12-14 (section 5).
   Recommendation: refuse it when read, as a malformed policy; consequence:
   no policy can say `true` and be evaluated as `false`.
6. **How an unknown version is refused.** Closed by the owner on 2026-12-14 (section 5). Recommendation: a validation error
   when the policy is read, not an `Admission` refusal with a new
   `RefusalCode`; consequence: no refusal code is added, and no
   `policy-eval` claim is written for a policy that was never evaluated.
7. **Order against spec 151.** Closed by the owner on 2026-12-14 (section 5). The delegation in the submitting party is
   151's. Recommendation: ratify and build this spec after 151; consequence:
   the delegation has one definition, and this spec waits on 151.

## Verification

Envelope tests show a policy written today serializing and digesting
unchanged; an absent and a `1` `policy_version` evaluated as version 2 with
`delegator_may_approve: false`; a version 3 policy refused when read; the
four rows of section 3.5; a `session` act, an act without `submission`, an
act bound to another record's digest and a decision carrying a delegation
each counted as no decision; and the compatibility, vector and differential
suites passing unchanged.

```verify:cli
cargo test -p statecraft-envelope --test admission_policy_v2
cargo test -p statecraft-envelope --test decision_bundle
cargo test -p statecraft-envelope --test admission_differential
cargo test -p statecraft-envelope --test cli_compat
cargo test -p statecraft-envelope --test vectors
cargo test -p statecraft-cli --test admission_dry_run
```
