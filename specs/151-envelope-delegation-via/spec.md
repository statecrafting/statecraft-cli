---
id: "151-envelope-delegation-via"
title: "The shared envelope records a delegated submission's means in via, gains the runner principal kind, and reads agent without ever minting it"
status: draft
implementation: pending
created: "2026-12-12"
summary: >
  Amends spec 005. The platform's design 12 (agent delegation), adopted
  2026-12-11, statecrafting/statecraft #160 (894672d), makes an agent a
  delegation from a human principal rather than a principal. Every submission
  made under a delegation names the human as the submitting party and the
  delegation as the means, in one member, via, on the registration and
  evidence envelopes and on the submitting party of the policy-eval
  attestation. The record's principal kinds are human, service and runner;
  the envelope's PrincipalKind is Human, Agent, Service and Org, and under the
  record Agent is historical: read, never minted. This spec gives the shared
  crate the typed via member and the runner kind, and stops it minting agent.
  Org is spec 152's. Nothing is built before ratification, and building it
  admits no delegated submission.
amends:
  - "005-acceptance-and-evidence"
depends_on:
  - "005-acceptance-and-evidence"
  - "038-hosted-client"
obligations:
  - id: "R-1"
    kind: requirement
    text: "PrincipalKind gains Runner, wire word runner. Agent is still decoded from agent, and no signing or encoding path of statecraft-envelope produces a new attestation, fact body or entry naming a principal of kind Agent: such a request fails with a validation error naming the historical kind, and a record already carrying agent decodes and verifies as before."
    anchor: "3-1-principal-kinds"
  - id: "R-2"
    kind: requirement
    text: "statecraft-envelope declares one typed via value, the single definition section 3.11 of spec 005 requires, with the members delegation, chain, execution (repository, spec, run, attempt, branchPrefix, host, hostKey) and claimed (provider, account, optional model), and reads and writes it as an optional member of the registration and evidence envelopes; a record without via reads exactly as today, and a via that is present but malformed is refused with a validation error, never ignored."
    anchor: "3-2-the-via-member"
  - id: "R-3"
    kind: requirement
    text: "No function of statecraft-envelope or statecraft-acceptance reads claimed.provider, claimed.account or claimed.model to decide admission, a dimension or a refusal; account is carried as an opaque label and model may be absent."
    anchor: "3-3-what-is-claimed"
  - id: "I-1"
    kind: invariant
    text: "Every value this product writes today serializes byte for byte as before; statecraft-envelope gains no dependency on a delegation-token library (Biscuit or another) and verifies no chain; hosted submit writes no via; nothing here admits a delegated submission."
    anchor: "3-4-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "The new tests decode agent and runner, refuse minting an agent principal, round-trip a registration and an evidence envelope with and without via, refuse a malformed via, and show admission unchanged when only claimed differs; the compatibility and vector suites pass unchanged."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/attestation.rs"
      - "crates/statecraft-envelope/src/fact.rs"
      - "crates/statecraft-envelope/src/admission.rs"
---

# 151: The envelope records a delegated submission's means

## 1. Purpose

The platform's design 12 (agent delegation), adopted 2026-12-11,
statecrafting/statecraft #160 (894672d), decides that an agent is a
delegation from a human principal, never a principal of its own. Two of its
consequences land in the envelope crate this product owns under spec 005:

1. **The record names the person.** A submission made under a delegation
   records the human as the submitting party and the delegation as the
   means, in a member named `via` (the record's "Record shape"). `via` sits
   on the registration and evidence envelopes and on the submitting party in
   the `statecraft/policy-eval/v1` attestation, and on nothing else.
2. **The kinds change.** The record's principal kinds are `human`, `service`
   and `runner` ("Principal kinds"). The envelope's `PrincipalKind`
   (`crates/statecraft-envelope/src/attestation.rs`) is `Human | Agent |
   Service | Org`, cited there from hqgit 010 B-6. Under the record `Agent`
   is historical only: read, never minted. What becomes of `Org` the record
   leaves to this product; spec 152 asks it.

The record's "Effect on the corpus" lists this product's 005 amendment as
"`via` and `PrincipalKind` in the envelope". This is that amendment. The
record changes no requirement by its adoption, and neither does this draft:
nothing is built before the owner ratifies it.

## 2. Territory

This spec establishes no file. The implementing change edits
`crates/statecraft-envelope/` (spec 005's) and adds tests there, under an
`extends` edge it declares in that change; a draft declares none.

## 3. Behavior

### 3.1 Principal kinds

| Kind | Wire word | After this spec |
|---|---|---|
| `Human` | `human` | Unchanged. |
| `Service` | `service` | Unchanged. |
| `Runner` | `runner` | New: a non-host submitter with its own identity, such as a CI runner (the record's table). |
| `Agent` | `agent` | Decoded as today, never minted. |
| `Org` | `org` | Unchanged by this spec; spec 152. |

"Never minted" means the crate refuses to sign or encode anything new that
names an `agent` principal, with a validation error that says the kind is
historical. Decoding, digesting and verifying a record that already carries
one are unchanged, because a reader that refused it would change what an
existing record reads as.

Adding `runner` is additive under spec 005 section 3.11, but a reader built
before it refuses the word (`unknown principal kind`). The platform consumes
this crate at a pinned revision (spec 005 section 3.17), so its pin moves
before any `runner` principal is written.

### 3.2 The via member

One type, declared once in `statecraft-envelope` and re-exported, never
redeclared. Its members are the record's:

| Member | Holds |
|---|---|
| `delegation` | The delegation id. |
| `chain` | The digest of the chain as presented. |
| `execution` | `repository`, `spec`, `run`, `attempt`, `branchPrefix`, `host` (the spec 127 host id), `hostKey`. |
| `claimed` | `provider`, `account`, and `model` when present. |

The crate reads and writes `via` as an optional member of the registration
and evidence envelopes. Absent, the record reads exactly as it does today.
Present, it is decoded whole into the typed value, and a `via` missing a
required member or carrying one of the wrong type is refused; it is never
dropped. The record makes `via` present if and only if a chain authorized the
request, and makes the platform issuer its writer and signer; the crate
cannot see the authorization, so that rule is the writer's and is not
checked here.

Where `via` sits in the `policy-eval` claim is section 6 question 2: the
claim this crate writes today (`admission::policy_eval_claim`) carries
`policy`, `inputs`, `decision` and `reasons`, and no submitting party.

### 3.3 What is claimed

`provider`, `account` and `model` are the host's statements, signed by the
host and not verified by the cell (the record). No admission check, dimension
or refusal reads them. `account` is an opaque label the owner assigns, never a
credential; `model` is provenance and may be absent.

### 3.4 What does not change

- Every serialization this product writes today, and the frozen CLI-facing
  half of spec 005 section 3.16; `tests/cli_compat.rs` and `tests/vectors.rs`
  hold it.
- The envelope verifies no chain. The record keeps any delegation-token
  library out of this crate and has the offline reader take `via`, signed by
  the issuer, as the fact; the reader's own change is spec 038's amendment.
- `hosted submit` (spec 038) writes no `via`. Until G-09's later acceptance
  contract is ratified, the platform admits no delegated submission, and
  building this spec enables none.

## 4. Out of scope

- `AdmissionPolicy` version 2: the submitting party `{ sub, delegation? }`,
  `delegatorMayApprove`, and a decision bound by submission digest. The
  record places these in the platform's spec 004 B-10, but the evaluator and
  the policy type are this crate's (section 6 question 3).
- The record's `actor` shape (`sub`, `kind`, `generation`); the envelope's
  `Principal` stays `{ kind, id }`.
- The `delegation.granted` and `delegation.revoked` facts, the `host.request`
  signing domain (spec 127's amendment), and spec 121's refresh token.
- The offline reader's reading of `via` (spec 038's amendment) and a
  delegated run's lifecycle (specs 083 and 003).

## 5. Resolved decisions

None yet.

## 6. Open for the owner

1. **Which text fixes the wire spelling.** The record's member names are
   illustrative JSON; the vocabulary is the platform's spec 003 B-7 and B-12,
   amended by its own spec. Recommendation: take the record's names as the
   spelling and ratify this spec after the platform's 003 amendment, changing
   only what that text spells differently; consequence: this spec waits on
   the platform's amendment, and the two products cannot drift on one
   member.
2. **Where `via` sits on the `policy-eval` attestation.** The claim has no
   submitting party today; the bundle reader takes the submitter from
   `revision.registered`'s `registeredBy` as a human principal.
   Recommendation: an optional claim member `submitter: { principal, via? }`,
   absent on every claim written today, added when the platform's text names
   it; consequence: the reader's comparison of `decision` and `reasons` is
   unchanged, and a delegated admission can be told from a direct one from
   the attestation alone.
3. **Who amends the shared evaluator for `AdmissionPolicy` version 2.** The
   record lists this product's 005 amendment as `via` and `PrincipalKind`
   only, while version 2 changes `AdmissionPolicy` and `admission::evaluate`,
   both defined here. Recommendation: a separate CLI amendment of 005,
   drafted after the platform's 004 B-10 amendment is ratified; consequence:
   this spec stays bounded, and version 2 has one definition, in this crate.
4. **A decision carrying `via`.** The record says a spec 009 human-act record
   never carries `via`. Recommendation: the bundle reader reports a decision
   attestation carrying `via` as a divergence, in spec 038's amendment;
   consequence: an agent's record can never be counted as a person's
   decision by this product's reader.

## Verification

The new tests decode every kind's wire word, refuse minting an `agent`
principal, round-trip both envelopes with and without `via`, refuse a
malformed `via`, show that admission is unchanged when only `claimed`
differs, and read the crate manifest for a delegation-token dependency. The
existing compatibility and vector suites pass unchanged.

Each line is one command.

```verify:cli
cargo test -p statecraft-envelope --test principal_kinds
cargo test -p statecraft-envelope --test delegation_via
cargo test -p statecraft-envelope --test cli_compat
cargo test -p statecraft-envelope --test vectors
```
