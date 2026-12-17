---
id: "152-org-principal-kind"
title: "What becomes of org as a principal kind, now that the platform's kinds are human, service and runner"
status: approved
implementation: complete
created: "2026-12-12"
summary: >
  Amends spec 007. The platform's design 12 (agent delegation), adopted
  2026-12-11, statecrafting/statecraft #160 (894672d), fixes the principal
  kinds as human, service and runner, makes the envelope's Agent historical,
  and leaves what becomes of Org to this product under its spec 007. No
  record either product writes names an org principal today, and no --json
  answer of this product carries a principal kind. This spec asks the owner
  to choose among three answers, recommends one, and requires only that the
  choice is recorded at ratification and applied to PrincipalKind and nothing
  else. Nothing is built before ratification.
amends:
  - "007-family-envelope"
  - "005-acceptance-and-evidence"
extends:
  # Section 2: the org refusal on PrincipalKind and its test in the envelope.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
depends_on:
  - "005-acceptance-and-evidence"
  - "007-family-envelope"
  - "151-envelope-delegation-via"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The owner's answer to section 6 question 1 is recorded as a dated entry in section 5 at ratification, and the implementing change applies it to PrincipalKind in statecraft-envelope, under an extends edge on spec 005's unit, and to no other type."
    anchor: "3-1-the-choice-and-where-it-lands"
  - id: "I-1"
    kind: invariant
    text: "No --json answer gains, loses or renames a member (spec 007 section 3.4); the kinds human, service, runner and agent are as spec 151 leaves them; no record this product writes today changes a byte."
    anchor: "3-2-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "The new test holds the chosen answer for the org wire word (decoded or refused, minted or not), and the family-envelope and compatibility suites pass unchanged."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/attestation.rs"
---

# 152: What becomes of org as a principal kind

## 1. Purpose

The platform's design 12 (agent delegation), adopted 2026-12-11,
statecrafting/statecraft #160 (894672d), fixes the principal kinds at
`human | service | runner` ("Principal kinds"). Of the shared envelope's
`PrincipalKind`, `Human | Agent | Service | Org`, it says that `Agent` is
historical only (read, never minted; spec 151) and that what becomes of `Org`
is this product's call under its spec 007. Its "Effect on the corpus" lists
this product's amendment as "007 (`Org`)".

Measured at this repository's `a7209fb8` and the platform's `main` of the
same day: no source here names `PrincipalKind::Org` outside the kind's own
decoder and word table; the platform's code names only `Human` and `Service`;
and no `--json` answer of this product carries a principal kind (the hosted
and admission answers report a principal's `id` only). `Org` is a word the
envelope decodes and nothing writes.

Spec 007 is the family envelope, every `--json` answer, and it owns no
principal type: its section 6 says the shared crate belongs to spec 005. The
type the choice changes is in `crates/statecraft-envelope/src/attestation.rs`.
This spec follows the record's assignment and amends 007; section 6 question
2 asks whether the edge should also name 005.

## 2. Territory

This spec establishes no file. The implementing change edits
`crates/statecraft-envelope/` (spec 005's) and adds a test there, under an
`extends` edge it declares in that change; a draft declares none.

## 3. Behavior

### 3.1 The choice and where it lands

The owner chooses one answer in section 6 question 1. At ratification it is
recorded as a dated entry in section 5, and the implementing change applies
it to `PrincipalKind` and to nothing else. Until then `org` decodes as it does
today.

### 3.2 What does not change

- Spec 007's envelope: no member of any `--json` answer moves.
- The other kinds, as spec 151 leaves them.
- The bytes of every record this product writes today.
- No delegated submission is admitted by anything here; the record's
  non-human block holds until G-09's later acceptance contract is ratified.

## 4. Out of scope

- Tenants and organizations as platform concepts; the record registers none
  as a principal kind.
- The other kinds, `via` and `AdmissionPolicy` (spec 151 and its section 6).

## 5. Resolved decisions

**2026-12-16 (owner's decision): ratified with every section 6
recommendation.**

1. `Org` becomes historical, like `Agent`: decoded, never minted. A record
   that ever named an `org` principal still reads, and the change is a
   refusal to mint, which spec 005 section 3.11 admits with no change to an
   existing serialization.
2. The spec amends `005-acceptance-and-evidence` beside
   `007-family-envelope`: the type is 005's, and 007 keeps the record's
   assignment of the call.

**2026-12-17: one historical predicate.** `PrincipalKind::is_historical`
holds `agent` and `org`, and spec 151's mint paths (the issuer, the entry and
attestation `extra` scan, the submitter) consult it, so `org` is refused
everywhere `agent` is and nowhere else. The refusal names the kind's wire word.

## 6. Open for the owner

1. **What `Org` becomes.** Closed by the owner on 2026-12-16 (section 5).
   The three answers:
   (a) historical, like `Agent`: decoded, never minted;
   (b) removed: `org` is refused as an unknown principal kind;
   (c) kept live: decoded and minted, for a signer that is an organization.
   Recommendation: (a); consequence: the crate keeps one more historical
   variant, any record that ever named an `org` principal still reads, and
   the change is a refusal to mint, which spec 005 section 3.11 admits
   without a change to an existing serialization. (b) is smaller but makes a
   reader refuse a word it accepted, which a pinned platform reader would
   then disagree with until its pin moved; (c) keeps a kind the record does
   not have, so a reader could meet an `org` principal the platform can never
   enrol.
2. **Which spec the edge names.** Closed by the owner on 2026-12-16
   (section 5). The record assigns the call to 007, but the
   type is 005's. Recommendation: at ratification, add
   `005-acceptance-and-evidence` to `amends` beside 007; consequence:
   `registry relationships 005` shows the change to its type, and 007 keeps
   the record's assignment.

## Verification

The new test decodes and encodes the `org` wire word under the chosen
answer. The family-envelope suite shows no `--json` member moved, and the
compatibility suite shows no written byte moved.

Each line is one command.

```verify:cli
cargo test -p statecraft-envelope --test org_principal_kind
cargo test -p statecraft-envelope --test cli_compat
cargo test -p statecraft-cli --test family_envelope
```
