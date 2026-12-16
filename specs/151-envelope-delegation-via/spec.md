---
id: "151-envelope-delegation-via"
title: "The shared envelope records a delegated submission's means in via, gains the runner principal kind, and reads agent without ever minting it"
status: approved
implementation: complete
created: "2026-12-12"
summary: >
  Amends spec 005. The platform's design 12 (agent delegation), adopted
  2026-12-11, statecrafting/statecraft #160 (894672d), makes an agent a
  delegation from a human principal rather than a principal, and the
  platform's spec 019 (statecraft 9ad5ef9, #182), approved with its open
  items settled on 2026-12-14, fixes the wire shape this spec follows. Every
  submission made under a delegation names the human as the submitting party
  and the delegation as the means, in one typed top-level member, via, on the
  registration envelope (revision.registered) and the evidence envelope (the
  statecraft/artifact/v1 claim), never a key of extra; via's members are
  spelled in camelCase and include branch on registrations only, recorded as
  claimed. statecraft/policy-eval/v1 gains an optional submitter with a
  principal and an optional via, absent on every claim written today. The
  record's principal kinds are human, service and runner; the envelope's
  PrincipalKind is Human, Agent, Service and Org, and under the record Agent
  is historical: read, never minted. This spec gives the shared crate the
  typed via member, the submitter member and the runner kind, and stops it
  minting agent. Org is spec 152's, AdmissionPolicy version 2 spec 161's,
  the offline reader spec 153's. Nothing is built before ratification, and
  building it admits no delegated submission.
amends:
  - "005-acceptance-and-evidence"
extends:
  # Section 2: the typed via and submitter members, the runner kind and the
  # agent refusal in the envelope, and the policy-eval writer's new optional
  # argument at the CLI's one test call site.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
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
    text: "statecraft-envelope declares one typed via value, the single definition section 3.11 of spec 005 requires, with the members delegation, chain, execution (repository, spec, run, attempt, branchPrefix, host, hostKey), branch (optional, a registration's only) and claimed (provider, account, optional model), spelled in camelCase as platform spec 019 section 3.2 writes them, and reads and writes it as an optional typed top-level member of the revision.registered body and of the statecraft/artifact/v1 claim; a record without via reads, encodes and hashes exactly as today, a via that is present but malformed is refused with a validation error, never ignored, and a via key in an attestation's or a fact's extra map is refused with a validation error, never carried as an untyped key."
    anchor: "3-2-the-via-member"
  - id: "R-3"
    kind: requirement
    text: "No function of statecraft-envelope or statecraft-acceptance reads claimed.provider, claimed.account, claimed.model or branch to decide admission, a dimension or a refusal; account is carried as an opaque label, model may be absent, and branch is carried as claimed."
    anchor: "3-3-what-is-claimed"
  - id: "R-4"
    kind: requirement
    text: "The statecraft/policy-eval/v1 claim gains one optional member, submitter, holding principal and an optional via of R-2's type; admission::policy_eval_claim writes it only when its caller supplies one, a claim without submitter encodes and hashes byte for byte as today, a claim with or without it decodes, and a submitter that is present but malformed is refused with a validation error."
    anchor: "3-4-the-submitter-member"
  - id: "I-1"
    kind: invariant
    text: "Every value this product writes today serializes byte for byte as before; statecraft-envelope gains no dependency on a delegation-token library (Biscuit or another) and verifies no chain; hosted submit writes no via and no submitter; nothing here admits a delegated submission."
    anchor: "3-5-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "The new tests decode agent and runner, refuse minting an agent principal, round-trip a revision.registered body and an artifact claim with and without via and a registration's via with and without branch, refuse a malformed via and a via in extra, round-trip a policy-eval claim with and without submitter and show one without it byte for byte as today, and show admission unchanged when only claimed or branch differs; the compatibility and vector suites pass unchanged."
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
delegation from a human principal, never a principal of its own. The
platform's spec 019 (statecraft 9ad5ef9, #182), approved with its open
items settled on 2026-12-14, carries that design into the platform's fact
vocabulary and registration facts and fixes the wire shape. Two of its
consequences land in the envelope crate this product owns under spec 005:

1. **The record names the person.** A submission made under a delegation
   records the human as the submitting party and the delegation as the
   means, in a member named `via` (019 B-2). `via` is a typed top-level
   member of the registration envelope (`revision.registered`) and of the
   evidence envelope (the `statecraft/artifact/v1` claim), and sits inside
   the optional `submitter` of the `statecraft/policy-eval/v1` claim; it
   sits on nothing else (019 B-3).
2. **The kinds change.** The record's principal kinds are `human`, `service`
   and `runner` ("Principal kinds"). The envelope's `PrincipalKind`
   (`crates/statecraft-envelope/src/attestation.rs`) is `Human | Agent |
   Service | Org`, cited there from hqgit 010 B-6. Under the record `Agent`
   is historical only: read, never minted. What becomes of `Org` the record
   leaves to this product; spec 152 asks it.

The record's "Effect on the corpus" lists this product's 005 amendment as
"`via` and `PrincipalKind` in the envelope", and 019 section 2 places the
typed `via` value and `PrincipalKind` in this crate. This is that
amendment. Neither the record nor 019 changes a requirement here by its
adoption, and neither does this draft: nothing is built before the owner
ratifies it.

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
redeclared. Its members are 019 section 3.2's, spelled as written there
(camelCase):

| Member | Holds |
|---|---|
| `delegation` | The delegation id. |
| `chain` | The digest of the chain as presented. |
| `execution` | `repository`, `spec`, `run`, `attempt`, `branchPrefix`, `host` (the spec 127 host id), `hostKey` (the host's enrolled key). |
| `branch` | The branch the registration request names; on a registration only, and claimed (019 B-5). |
| `claimed` | `provider`, `account`, and `model` when present. |

The crate reads and writes `via` as an optional typed top-level member of
the `revision.registered` body and of the `statecraft/artifact/v1` claim.
Absent, the record reads, encodes and hashes exactly as it does today.
Present, it is decoded whole into the typed value, and a `via` missing a
required member or carrying one of the wrong type is refused; it is never
dropped. A `via` key in an attestation's or a fact's `extra` map is
refused: `extra` is untyped, so it is no place for a security-relevant
member (019 B-2, its negative case R-7).

019 makes `via` present if and only if a chain authorized the request,
makes the platform issuer its writer and signer, makes the record's
principal the Root's human whenever `via` is present, and has the cell
refuse a delegated registration `delegation-scope` when its `branch` is
missing or outside `branchPrefix`. The crate cannot see the authorization
or the Execution block, so those rules are the writer's and are not
checked here.

### 3.3 What is claimed

`provider`, `account` and `model` are the host's statements, signed by the
host and not verified by the cell (019 B-3). No admission check, dimension
or refusal reads them. `account` is an opaque label the owner assigns, never
a credential; `model` is provenance and may be absent. `branch` is recorded
as claimed until the platform's spec 009 M-8 forge read verifies it, and no
admission check here reads it either.

### 3.4 The submitter member

The claim this crate writes today (`admission::policy_eval_claim`) carries
`policy`, `inputs`, `decision` and `reasons`, and no submitting party. 019
B-2 adds one optional member, `submitter: { principal, via? }`: a claim
evaluating a delegated submission carries it with `via`, a direct one may
carry it without, and every claim written before 019 has none.
`policy_eval_claim` writes `submitter` only when its caller supplies one,
so every claim written today keeps its bytes and its digest. A claim with
or without `submitter` decodes; a malformed one is refused. The reader's
comparison of `decision` and `reasons` is unchanged, and a delegated
admission can be told from a direct one from the attestation alone.

### 3.5 What does not change

- Every serialization this product writes today, and the frozen CLI-facing
  half of spec 005 section 3.16; `tests/cli_compat.rs` and `tests/vectors.rs`
  hold it.
- The envelope verifies no chain. The record keeps any delegation-token
  library out of this crate and has the offline reader take `via`, signed by
  the issuer, as the fact; the reader's own change is spec 153.
- `hosted submit` (spec 038) writes no `via` and no `submitter`. Until
  G-09's later acceptance contract is ratified, the platform admits no
  delegated submission (019 section 3.7), and building this spec enables
  none.

## 4. Out of scope

- `AdmissionPolicy` version 2: the submitting party with an optional
  delegation, `delegatorMayApprove`, and a decision bound by submission
  digest. Spec 161 carries it into this crate.
- The record's `actor` shape (`sub`, `kind`, `generation`); the envelope's
  `Principal` stays `{ kind, id }`.
- The `delegation.granted { id, tenantId, sub, role, repositories, specs,
  operations, notAfter, actRef }` and `delegation.revoked { id, by, reason }`
  facts (019 B-1), their retention and their place in a decision bundle
  (019 B-6), the `host.request` signing domain (spec 127's amendment), and
  spec 121's refresh token.
- The offline reader's reading of `via` and `submitter`, and its divergence
  for a decision carrying `via` (spec 153), and a delegated run's lifecycle
  and the host's branch-prefix refusal (spec 154).

## 5. Resolved decisions

**2026-12-14: settled by platform spec 019 (statecraft 9ad5ef9, PR #182).**
Not an owner decision of this spec's ratification, which stays the owner's;
019's settled text answers four of this spec's questions and adds two
members, and section 3 follows it.

- **Wire spelling (question 1).** camelCase, as 019 section 3.2 writes the
  members (`branchPrefix`, `hostKey`); this spec follows 019 and changes
  no member name.
- **Where `via` sits (question 2).** `policy-eval/v1` gains an optional
  `submitter: { principal, via? }`, absent on every existing claim; `via`
  is a typed top-level member of the artifact claim and of
  `revision.registered`, never a key of `extra` (019 B-2). Section 3.2 and
  3.4, R-2 and R-4.
- **`via.branch`.** A delegated registration carries `branch`, recorded in
  `via.branch` as claimed (019 B-5); the `delegation-scope` refusal is the
  cell's. R-2 and R-3.
- **Who amends the evaluator for version 2 (question 3).** Spec 161, a
  separate amendment of 005 (PR #761, draft), which depends on this spec.
- **A decision carrying `via` (question 4).** The platform's writer refuses
  it (019 B-3), and this product's reader reports one as a divergence, in
  spec 153.

**2026-12-14: the platform side of section 6 items 5, 6, 8 and 9, and the
grant nesting.** This spec's reader matches the platform's contract on each:
`submitter.principal` is the envelope's `Principal { kind, id }` (item 5);
the `policy-eval` claim carries no version member, so the reader resolves the
version through the policy digest and refuses version 2 per spec 161 (item
6); spec 153 reports `via` on a human act, an `approval/v1` or a
`change-request/v1` claim as a divergence (item 8); the `registered_by` key
is a defect the build fixes (item 9); and the grant body nests `specs` per
repository, `repositories: [{ repository, specs }]`, as spec 018's subject
does. Each item stays open until the owner ratifies it.

**2026-12-14 (owner's decision): ratified with every section 6
recommendation.** Items 1 to 4 were settled by platform 019 (above). The
owner took the recommendations on the rest:

5. `submitter.principal` is the envelope's `Principal { kind, id }`.
6. The `policy-eval` claim gains no version member; a reader resolves the
   policy by its digest and refuses version 2 there (spec 161).
7. Spec 153 is amended in place to read and verify the delegation facts a
   bundle carries; this spec stays type-only.
8. Spec 153 reports `via` on a human act, an `approval/v1` or a
   `change-request/v1` claim as a divergence.
9. The implementing change corrects the fact registry's `registered_by` key
   on `revision.registered` to `registeredBy`.

**2026-12-16: the build.** `statecraft_envelope::via` declares `Via`,
`Execution`, `Claimed` and `Submitter`, with `registration_via`,
`with_registration_via`, `artifact_via`, `with_artifact_via` and
`policy_eval_submitter`; `admission::policy_eval_claim` takes a fourth
argument, `Option<&Submitter>`. Where section 3 is silent:

- Every `via` member is non-empty text, `attempt` included, and the value
  is decoded whole: a missing, mistyped, empty or unknown member is refused.
- `branch` on an artifact claim is refused (a registration's only); a
  `submitter.via` may carry it, being the evaluated registration's.
- "Never minted" is enforced where a record is made: `issue` refuses an
  `agent` issuer, and `issue`, `UnsignedEntry::sign`, `Submitter::new` and
  the two `via` writers refuse any map of exactly `kind` and `id` whose kind
  is `agent`. A decoded `submitter` refuses one too, since no claim before
  this spec carried a submitter. `Principal::new` and every other read stay
  as they were.
- `via` in `extra` is refused by `issue`, by both decoders and by
  `FactRegistry::check` on any kind; the predicate and fact registries
  decode `via` and `submitter` when present.

## 6. Open for the owner

1. **Which text fixes the wire spelling.** Settled by platform 019 on
   2026-12-14 (section 5).
2. **Where `via` sits on the `policy-eval` attestation.** Settled by
   platform 019 on 2026-12-14 (section 5).
3. **Who amends the shared evaluator for `AdmissionPolicy` version 2.**
   Settled by platform 019 on 2026-12-14 (section 5): spec 161.
4. **A decision carrying `via`.** Settled by platform 019 on 2026-12-14
   (section 5).
5. **The encoding of `submitter.principal`.** Closed by the owner on
   2026-12-14 (section 5). 019 names the member and not
   its shape. Recommendation: the envelope's `Principal { kind, id }`,
   confirmed with the platform before the build; consequence: one principal
   shape across the envelope, and if the platform writes a bare `sub`
   instead, R-4 changes before any code is written.
6. **The policy version in the `policy-eval` claim.** Closed by the owner on
   2026-12-14 (section 5). 019 B-2 calls
   `submitter` safe under `v1` because version 2's `policyVersion` "sits in
   the same claim", but the claim this crate writes names the policy only by
   digest. Recommendation: add no member here; a reader resolves the policy
   by that digest and refuses version 2 there, as spec 161 requires;
   consequence: the claim's shape changes by `submitter` alone, and the
   platform's sentence is corrected on its side if it meant a new member.
7. **Who reads the delegation facts a bundle now carries.** Closed by the owner on
   2026-12-14 (section 5). 019 B-6 puts
   each referenced `delegation.granted` and `delegation.revoked` fact, with
   its `platform`-scope inclusion proof, in a decision bundle; spec 153
   says the bundle carries none. Recommendation: amend spec 153 in place
   (it is a draft) to read and verify them, and register both kinds in this
   crate's fact registry only there, if at all; consequence: this spec
   stays type-only, and the reader's change to `bundle.rs` lives in one
   spec.
8. **Records that never carry `via`.** Closed by the owner on
   2026-12-14 (section 5). 019 B-3 extends the rule beyond
   decisions: `statecraft/approval/v1` and `statecraft/change-request/v1`
   claims never carry it either. Recommendation: spec 153 reports `via` on
   any of the three as a divergence; consequence: the reader matches the
   writer's refusal, and this crate adds no per-predicate rule.
9. **Snake case in the shared fact registry.** Closed by the owner on
   2026-12-14 (section 5). 019 says the registration
   facts are camelCase, and the platform writes `registeredBy`, which
   `bundle.rs` reads, but `FactRegistry::first_slice` requires
   `registered_by` on `revision.registered`, so a platform fact would check
   `Invalid` there. Recommendation: correct that key in the implementing
   change, since `via` joins the same body; consequence: the registry and
   the reader agree, at the cost of one required key changing in a
   validator nothing else in this workspace calls today.

## Verification

The new tests decode every kind's wire word, refuse minting an `agent`
principal, round-trip a `revision.registered` body and an artifact claim
with and without `via` and a registration's `via` with and without
`branch`, refuse a malformed `via` and a `via` in `extra`, round-trip a
`policy-eval` claim with and without `submitter` and show one without it
byte for byte as today, show that admission is unchanged when only
`claimed` or `branch` differs, and read the crate manifest for a
delegation-token dependency. The existing compatibility and vector suites
pass unchanged.

Each line is one command.

```verify:cli
cargo test -p statecraft-envelope --test principal_kinds
cargo test -p statecraft-envelope --test delegation_via
cargo test -p statecraft-envelope --test cli_compat
cargo test -p statecraft-envelope --test vectors
```
