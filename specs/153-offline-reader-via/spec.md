---
id: "153-offline-reader-via"
title: "The offline decision-bundle reader takes a submission's via member, signed by the issuer, as the fact and does not re-verify the delegation chain"
status: approved
implementation: complete
created: "2026-12-12"
summary: >
  Amends spec 038. The platform's design 12 (agent delegation), adopted
  2026-12-11, statecrafting/statecraft #160 (894672d), has every submission
  made under a delegation carry one member, via: the delegation id, the
  digest of the chain as presented, the Execution block's members and the
  host's claimed provider, account and model. The issuer writes and signs it
  as part of the record it sits in. The design rules that the offline reader
  of spec 038 takes via, under that signature, as the fact, does not
  re-verify the chain, and admits no delegation code into the envelope crate.
  This spec makes the reader read, report and respect via under those rules,
  and read and verify the delegation.granted and delegation.revoked facts
  platform spec 019 B-6 puts in a bundle for each delegation its records
  name.
  Nothing is built before ratification, and no delegated submission is
  admitted until G-09's later acceptance contract is ratified.
amends:
  - "038-hosted-client"
extends:
  # Section 2: the bundle reader's via, the delegation facts and their
  # registration in the fact registry, in 005's crate.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  # Section 3.4: the hosted decision answer, in 006's binary.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "005-acceptance-and-evidence"
  - "007-family-envelope"
  - "035-offline-issuer-contract"
  - "038-hosted-client"
  - "151-envelope-delegation-via"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The bundle reader reads via on a revision.registered fact and a statecraft/artifact/v1 claim, and on the submitter of a policy-eval attestation, as part of the entry the issuer signed: it is trusted exactly when that entry's hash and signature verify under spec 038 section 3.6, and the reader never verifies the delegation chain, the chain digest, a block's signature or the delegation's revocation."
    anchor: "3-1-via-is-the-fact"
  - id: "R-2"
    kind: requirement
    text: "A via member whose actor is not a principal of kind human, or a via member on a human-act record (a decision), a statecraft/approval/v1 claim or a statecraft/change-request/v1 claim, is a divergence naming the entry; a record without via reads exactly as it does under spec 038 today."
    anchor: "3-2-where-via-may-appear"
  - id: "R-3"
    kind: requirement
    text: "Re-evaluated admission never reads a submission that carries via as a direct submission: the delegation id is part of the submitting party the reader re-evaluates with, and where the reader cannot evaluate a delegated submission under the pinned policy it reports admission as not reproduced."
    anchor: "3-3-admission-keeps-the-delegation"
  - id: "R-4"
    kind: requirement
    text: "hosted decision reports, for each entry carrying via, the human actor, the delegation id, the chain digest and the Execution block's members, and reports provider, account and model only under claimed, never as verified; the answer states that the reader saw no revocation and checked no chain."
    anchor: "3-4-what-the-answer-says"
  - id: "R-5"
    kind: requirement
    text: "The reader reads each delegation.granted and delegation.revoked fact a bundle carries and verifies its signature and its platform-scope inclusion proof under the pinned root set; a fact that fails either check, a delegation named by a via with no delegation.granted fact in the bundle, and a platform-scope fact of any other kind or for a delegation no via names, are each a divergence naming the fact or the entry; hosted decision reports a verified delegation.revoked fact beside every entry whose via names its delegation."
    anchor: "3-5-the-delegation-facts"
  - id: "I-1"
    kind: invariant
    text: "The envelope crate gains no delegation-chain, Biscuit or Datalog code and no dependency for one, and stays free of file, clock, entropy and network access."
    anchor: "3-6-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "A bundle whose evidence entry carries via verifies and reports the actor, delegation, chain digest, execution members and claimed members; the same bundle with via altered fails the entry's signature; via on a decision, and via under an actor of kind service, are divergences, as is via on an approval/v1 or change-request/v1 claim; a bundle carrying the referenced delegation.granted and delegation.revoked facts verifies and reports the revocation, and one missing the granted fact, with an altered fact or proof, or with an unreferenced platform-scope fact, diverges; a delegated submission is never re-evaluated as direct; every existing bundle fixture without via reads unchanged."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/bundle.rs"
      - "crates/statecraft-envelope/tests/decision_bundle.rs"
      - "crates/statecraft-cli/src/hosted.rs"
      - "crates/statecraft-cli/tests/hosted.rs"
---

# 153: The offline reader takes via as the fact

## 1. Purpose

The platform's design 12 (agent delegation), adopted 2026-12-11,
statecrafting/statecraft #160 (894672d), makes an agent a delegation from a
human principal, never a principal. Its section "Record shape" gives every
submission made under a delegation one member, `via`, written and signed by
the platform issuer as part of the record it sits in:

```json
{
  "actor": { "sub": "bartekus", "kind": "human", "generation": 4 },
  "via": {
    "delegation": "dlg_...",
    "chain": "sha256:...",
    "execution": {
      "repository": "...", "spec": "042-...", "run": "...", "attempt": 1,
      "branchPrefix": "agent/042/r1",
      "host": "<127 host id>", "hostKey": "ed25519:..."
    },
    "claimed": { "provider": "openai", "account": "acct-2", "model": "..." }
  }
}
```

Its paragraph "Offline reading" names this product: "The offline reader
(statecraft-cli spec 038) takes `via`, signed by the issuer and carrying the
chain digest, as the fact. It does not re-verify the chain, and no Biscuit
code enters the envelope crate." Its section "Effect on the corpus" lists
spec 038 among the specs this repository amends for it. This spec is that
amendment.

Spec 038 section 3.6 reads the cell's decision bundle and knows nothing of
`via`: its reader ignores extra members, so a delegated submission would
verify and read as the person's own, which the design's presence rule exists
to prevent.

Nothing in this spec is built before the owner ratifies it. No delegated
submission is admitted by any cell until the design's acceptance contract
(G-09's later contract) is ratified; until then a bundle with `via` exists
only as a fixture.

## 2. Territory

This spec establishes no file. The implementing change extends the bundle
reader in `crates/statecraft-envelope/` (spec 005's crate, which spec 038
already extends) and the `hosted decision` answer in
`crates/statecraft-cli/`, and declares its additive `extends` edges then; a
draft declares none. The two `delegation.*` fact kinds are registered in the
envelope crate's fact registry by this spec's change, not by spec 151, which
stays type-only (spec 151 section 5, item 7).

## 3. Behavior

### 3.1 `via` is the fact

1. The reader reads `via` where platform spec 019 B-2 places it: as a typed
   top-level member of the `revision.registered` fact (the registration) and
   of the `statecraft/artifact/v1` claim (the evidence), and in the
   `submitter` member of a `statecraft/policy-eval/v1` attestation. The
   `via` type is spec 151's; this spec writes no second one.
2. `via` is a member of the entry the issuer signed. Spec 038 section 3.6
   rule 3 already recomputes that entry's hash and signature against the
   operator's pinned root set; a `via` member is trusted exactly when that
   check passes, and an altered `via` fails it like any altered byte.
3. The reader does not verify the chain the `chain` digest names, a block's
   signature, the Root's expiry, the human's generation or a revocation. It
   holds no chain to verify: the design keeps Execution blocks with the
   cell's run record, not in the bundle.

### 3.2 Where `via` may appear

The design fixes the shape, and the reader holds a bundle to it:

| Entry | `via` | Reader |
|---|---|---|
| Registration or evidence record, `actor.kind` `human` | present | Reported (section 3.4). |
| The same, no `via` | absent | Read exactly as spec 038 reads it today. |
| Any record carrying `via` whose actor is not of kind `human` | present | Divergence naming the entry. |
| A human-act record (a decision) | present | Divergence naming the entry: the design says a human-act record never carries `via`. |
| A `statecraft/approval/v1` or `statecraft/change-request/v1` claim | present | Divergence naming the entry: platform spec 019 B-3 says neither ever carries `via`. |

### 3.3 Admission keeps the delegation

Spec 038 section 5 re-evaluates admission "with the submitter read from
`registeredBy` as a human principal". The design makes the submitting party
`{ sub, delegation? }` and has `AdmissionPolicy` version 2 judge a delegated
submission differently from a direct one. So:

1. When the submission carries `via`, the delegation id is part of the
   submitting party the reader re-evaluates with. It is never dropped to
   reproduce a direct submission's result.
2. When the reader cannot evaluate that party under the pinned policy, it
   reports admission as not reproduced, which spec 038 section 3.6 rule 4
   already makes a finding (exit 1).

### 3.4 What the answer says

1. For each entry carrying `via`, `hosted decision` reports the human actor,
   `via.delegation`, `via.chain` and every member of `via.execution`, as
   recorded. The human output reads them aloud in the design's form:
   "bartekus, via delegation dlg_..., on host mbp-2, using account acct-2
   (claimed)".
2. `provider`, `account` and `model` appear only under `claimed`, in the
   `--json` answer and the human output alike. The design says the host
   states them and the cell verifies the signature, not the claim; no reader
   output presents them as verified.
3. When the bundle carries a verified `delegation.revoked` fact for the
   delegation an entry's `via` names, the answer reports it beside that
   entry: the revoking principal and the reason, as recorded (section 3.5).
4. The answer states what it does not establish, as constitution X requires:
   that the delegation was unrevoked when the submission was made, since
   the facts sit in the `platform` scope and the submission in the
   repository's, and the reader orders no entry across scopes; and that the
   chain the digest names was valid. Only the cell's online check decides a
   revocation's effect (the design's residual "Offline verification is
   advisory").

### 3.5 The delegation facts

Platform spec 019 B-6 has a repository's decision bundle carry, for each
delegation its records' `via`s name, that delegation's `delegation.granted`
fact and its `delegation.revoked` fact when one exists, each with its
inclusion proof in the `platform` scope, and no other fact of that scope.
The bodies are 019 B-1's, as its 2026-12-14 entry encodes them:
`delegation.granted { id, tenantId, sub, role, repositories, operations,
notAfter, actRef }`, where `repositories` is a non-empty list of
`{ repository, specs }` and each `specs` is `"any"` or a list of spec ids,
with no top-level `specs` key; and `delegation.revoked { id, by, reason }`;
camelCase, unknown members kept.

1. The reader verifies each such fact's issuer signature and its
   `platform`-scope inclusion proof under the pinned root set, as spec 038
   section 3.6 verifies a repository-scope entry. A fact that fails either
   is a divergence naming it.
2. A `via` whose delegation has no `delegation.granted` fact in the bundle
   is a divergence naming the entry: 019 B-6 never prunes a referenced
   grant, so its absence is the bundle's defect.
3. A `platform`-scope fact of any other kind, or a `delegation.*` fact for
   a delegation no `via` in the bundle names, is a divergence naming the
   fact: the bundle exposes no unrelated delegation.
4. The reader checks no member of a grant against the submission (its
   `repositories` reach, `operations` or `notAfter`): admitting the
   submission under the grant was the cell's online act, and section 3.1
   rule 3 holds.

### 3.6 What does not change

- The envelope crate's purity, and every check spec 038 section 3.6 and its
  section 5 make. No delegation-chain, Biscuit or Datalog code, and no
  dependency for one, enters it.
- The pinned root set: `via` is read under the root set the operator pinned,
  never one the bundle or the cell supplies.
- `hosted submit`. The CLI never writes `via`; the issuer does.

## 4. Out of scope

- Verifying a delegation chain anywhere in this product.
- The `via` type and `PrincipalKind` in the shared envelope, which the
  design gives to an amendment of spec 005.
- `AdmissionPolicy` version 2 in the shared evaluator.
- Submitting under a delegation (the amendment of specs 083 and 003).
- Checking a submission against its grant's scope offline (section 3.5
  rule 4).
- The `principal.*` facts of the `platform` scope.

## 5. Resolved decisions

**2026-12-11: the reader takes `via` as the fact and does not re-verify the
chain.** Decided by the adopted design ("Offline reading"); this spec
records it and does not reopen it.

**2026-12-16: the reader reads and verifies the delegation facts a bundle
carries, and reports `via` on an approval or change-request claim.** Spec
151's ratification (its section 5, items 7 and 8) amends this draft in
place: the reader of platform spec 019 B-6's `delegation.granted` and
`delegation.revoked` facts lives here, so spec 151 stays type-only and the
change to `bundle.rs` lives in one spec; and the reader matches 019 B-3's
writer refusal on the three human-decision predicates. Section 3.1 rule 1
names 019 B-2's placement of `via`.

**2026-12-16 (owner's decision): ratified with every section 6
recommendation.**

1. A delegated submission's admission is reported as not reproduced while
   the shared evaluator cannot judge it under the pinned policy; spec 161,
   which carries `AdmissionPolicy` version 2, has since landed (#782), so
   the reader re-evaluates such a submission with no further amendment
   here.
2. This spec depends on spec 151 and is built after it: the reader uses
   spec 151's `via` type and writes no second one.
3. The reader reads `via` beside `registeredBy` in the
   `revision.registered` fact, where platform spec 019 B-2 places it, and
   section 3.1 rule 1 stands as written.

**2026-12-17: readings for the build, where this spec is silent.**

1. The bundle carries the delegation facts as platform spec 019 B-6 builds
   them: an optional `delegations { entries, facts }`, absent when no record
   carries `via`. `entries` is one run of the `platform` scope's entries
   from its first; `facts` holds each carried fact by `<codec>:<hex>`. A
   fact's inclusion proof is the run up to the entry committing to it. The
   run's first entry must be parentless and commit to the identity of the
   issuer that the pinned set enrols in the `platform` scope, each later
   entry must name the previous with a later clock, and every entry must
   verify under a key eligible in that scope at its time. A carried fact
   must hash to its identifier and be the payload of a run entry.
2. The actor section 3.2 holds to `human` is `registeredBy` on the
   registration, read as a human principal as section 3.3 reads it (a
   `via` with no `registeredBy` is a divergence); `submitted_by` on an
   artifact claim; and `submitter.principal` on a policy-eval claim.
3. `via` on a human-act, approval or change-request record is looked for
   at the claim's top level and in its spec 009 `extra` member. A decision
   read from a bundle therefore never carries a delegation of its own.
4. The reader cannot evaluate a delegated submission (section 3.3 rule 2)
   under a version 1 policy, which judges no delegation, so evaluating
   under it would read the submission as direct. Nor can it when the
   recorded claim names a different delegation from the registration's,
   or none; a claim without `submitter.via` names none.

## 6. Open for the owner

1. **Reproducing admission under version 2.** Closed by the owner on
   2026-12-16 (section 5). The shared evaluator knows
   `AdmissionPolicy` version 1 only. Recommendation: this spec reports a
   delegated submission's admission as not reproduced until spec 161, the
   amendment of spec 005 that carries version 2, lands, and the reader then
   re-evaluates it with no further amendment here; consequence: until then
   every bundle with a delegated submission exits 1, which no cell produces
   before G-09's contract.
2. **Order against the amendment of spec 005.** Closed by the owner on
   2026-12-16 (section 5). The reader needs the `via`
   type that amendment, spec 151, defines. Recommendation: this spec depends
   on spec 151 and is built after it; consequence: no second `via` type is written here.
3. **The registration record.** Closed by the owner on 2026-12-16
   (section 5). The design puts `via` on "the registration
   and evidence envelopes"; the bundle carries registration as the
   `revision.registered` fact with `registeredBy`. Platform spec 019 B-2
   places `via` as a typed top-level member of that fact's body.
   Recommendation: read `via` beside `registeredBy` in that fact, as 019
   B-2 places it; consequence: section 3.1 rule 1 stands as written.

## Verification

The envelope tests read fixture bundles signed under a test issuer; the CLI
test drives `hosted decision` over the same fixtures. Each line is one
command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-envelope --locked --test decision_bundle via_
cargo test -p statecraft-cli --locked --test hosted hosted_decision_via_
```
