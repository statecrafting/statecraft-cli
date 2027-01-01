---
id: "170-admission-policy-v3"
title: "AdmissionPolicy version 3 in the shared envelope: a delegated review or run decision counts only with signed evidence of independence for the candidate and a delegation chain rooted in the owner's pinned key set, as platform spec 021 requests"
status: approved
implementation: in-progress
created: "2026-12-18"
summary: >
  Amends specs 161 and 153. Platform spec 021 (approved 2026-12-18) asks in
  its section 3.8 for a policy version after 2 under which a delegated
  review.decide or run.decide counts only with 021 B-4's evidence of
  independence and a chain verified from the owner's pinned key set (021
  B-7). Version 3 is version 2 plus one switch, off by default and then
  identical to version 2. Earlier versions keep 161's rule 3, readers of
  versions 1 and 2 refuse version 3, and the evaluator stays pure. Until this
  is built a delegated decision confers nothing on admission.
amends:
  - "161-admission-policy-v2"
  - "153-offline-reader-via"
extends:
  # Section 2: the policy members and version reading, the typed inputs and
  # sections 3.3 and 3.4 in the evaluator.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
depends_on:
  - "005-acceptance-and-evidence"
  - "035-offline-issuer-contract"
  - "038-hosted-client"
  - "082-judges-and-decision"
  - "127-host-signing-key"
  - "150-host-request-and-commit-key"
  - "151-envelope-delegation-via"
  - "152-org-principal-kind"
  - "153-offline-reader-via"
  - "161-admission-policy-v2"
obligations:
  - id: "R-1"
    kind: requirement
    text: "AdmissionPolicy keeps every member it has and gains count_delegated_decisions, a bool defaulting to false and skipped at its default, and critical_decision_kinds, a list of review.decide and run.decide defaulting to empty and skipped when empty, refused when read if unsorted, repeating a kind or naming any other word; a version 3 policy carries policy_version 3; a policy of version 1 or 2 carrying count_delegated_decisions true or a non-empty critical_decision_kinds is refused when read; every policy written before this spec serializes byte for byte as before and keeps its digest."
    anchor: "3-1-the-policy-type"
  - id: "R-2"
    kind: requirement
    text: "Absent, 1 and 2 policy_version read as spec 161 reads them; 3 is read as version 3; any other version is refused when read with a validation error naming it; a version 3 policy with count_delegated_decisions false returns, for every input, the same admission, reasons and trace as the same policy at version 2."
    anchor: "3-2-reading-a-version"
  - id: "R-3"
    kind: requirement
    text: "Under a version 3 policy with count_delegated_decisions true, a decision carrying a delegation is counted only when every condition of section 3.3 holds: it is a review.decide or run.decide bound by submission to the digest of the revision.registered record evaluated, the submission names its authoring attempt, the decision is not made under that attempt or the submission's delegation, its chain is rooted in an owner root of the operator's pinned root set, the grant's own act named by its actRef is in the bundle, verified and a passkey human act (an idp-assured grant counts it as none), its delegation is unexpired and not revoked in the bundle, and section 3.4's independence evidence is present; any condition that fails or cannot be read counts it as no decision."
    anchor: "3-3-when-a-delegated-decision-counts"
  - id: "R-4"
    kind: requirement
    text: "Independence evidence is the acceptance in force for the candidate tree with word accepted, at least one judge record naming that acceptance whose verdict is in force and no-findings, and no in-force judge record with findings, each naming the candidate tree the registration names, each produced by a session whose recorded identity differs from the authoring attempt's as read from the authoring attempt's own record, each judge record, when the policy's critical_decision_kinds names the decision's kind, produced by a host other than the authoring attempt's or by the cell, and each signed by a host key a version 3 root set enrols for the host id the record names, eligible and unrevoked at the record's time, or, for a record that names no host and that the cell produced, by the issuer under spec 038 section 3.6; a commit-signing key, an owner root and a self-anchored key never qualify."
    anchor: "3-4-the-evidence-of-independence"
  - id: "R-5"
    kind: requirement
    text: "Under a bundle whose pinned policy is version 3 with count_delegated_decisions true, the bundle reader reads via on a decision's claim as spec 151's type instead of reporting it as a divergence, and supplies the evaluator the decision's delegation, its recorded chain root and expiry, any delegation.revoked fact for it, and the evidence records with their signature verdicts; under every other policy spec 153 section 3.2 holds unchanged."
    anchor: "3-6-the-bundle-reader"
  - id: "I-1"
    kind: invariant
    text: "Rules 1 and 2 of spec 161 section 3.4 for every undelegated decision, rule 2 for every delegated one, every evaluation under versions 1 and 2, delegator_may_approve and the truth table of spec 161 section 3.5, hash-pinning and the statecraft/policy-eval/v1 claim are unchanged; the envelope gains no delegation-chain, Biscuit or Datalog code and no dependency, and stays free of file, clock, entropy and network access."
    anchor: "3-7-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Envelope tests show policies of versions 1 and 2 serializing, digesting and evaluating unchanged; version 4 refused when read; a version 1 or 2 policy with count_delegated_decisions true, or with a non-empty critical_decision_kinds, refused; a critical_decision_kinds list unsorted, repeating a kind or naming any other word refused when read; version 3 with the switch off equal to version 2 on every fixture; under the switch on, a delegated decision counted with full evidence and counted as none for each missing or failing condition of sections 3.3 and 3.4 in turn, a grant whose own act is idp-assured or absent from the bundle among them; a judge record from the authoring host in another session accepted for a kind critical_decision_kinds does not name and refused for one it names, and an acceptance record from the authoring host in another session accepted for either; and the compatibility, vector, differential and decision-bundle suites passing unchanged."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/admission.rs"
      - "crates/statecraft-envelope/src/dimensions.rs"
      - "crates/statecraft-envelope/src/bundle.rs"
      - "crates/statecraft-envelope/src/host.rs"
      - "crates/statecraft-envelope/tests/admission_policy_v2.rs"
      - "crates/statecraft-envelope/tests/decision_bundle.rs"
---

# 170: AdmissionPolicy version 3 in the shared envelope

## 1. Purpose

Spec 161 section 3.4 counts a decision only if, by rule 3, "it carries no
delegation: nothing submitted under a delegation is a decision under any
policy version (017 B-5)". Spec 169 section 6 item 8 states the conflict with platform spec 021, which
lets a delegation chain stand behind an act. 021 section 3.8 asks for a new
version (section 5); this is it. Earlier versions keep rule 3 as written.

## 2. Territory

This spec establishes no file. The implementing change edits
`crates/statecraft-envelope/` (`dimensions.rs` for the member and the
version, `admission.rs` for the rule, `bundle.rs` for the reader) and
declares its additive `extends` edge on spec
005-acceptance-and-evidence, which establishes `crates/statecraft-envelope/`
(as spec 161's edge does); a draft declares none. Because `hosted decision`
shows each delegated decision's counted state and the condition it failed,
in `--json` too (section 5), the implementing change also edits
`crates/statecraft-cli/` and declares the additive `extends` edge on the spec
that establishes it. No other crate changes.

## 3. Behavior

### 3.1 The policy type

As version 2 (161 section 3.1), not a second type; two members are added:

| Member | Type | Default | On the wire |
|---|---|---|---|
| `count_delegated_decisions` | `bool` | `false` | skipped at its default |
| `critical_decision_kinds` | list of `review.decide`, `run.decide` | empty | skipped when empty; sorted, no repeats, any other word refused when read |

A version 3 policy carries `policy_version: 3`. The switch is one `bool`,
off by default, and `critical_decision_kinds` is empty by default (section
5). A version 1 or 2 policy carrying either member set (`true`, or a
non-empty list) is refused when read, as 161 refuses a version 1 policy with
`delegator_may_approve: true`, so no policy says `true` and evaluates as
`false`.

### 3.2 Reading a version

| `policy_version` | Read as |
|---|---|
| absent, `1` | version 1, as spec 161 |
| `2` | version 2, as spec 161 |
| `3` | version 3 |
| any other | refused when read, a validation error naming it; never evaluated |

**Version 3 with the switch off is version 2:** every check, reason and
trace equals the same policy's at `policy_version: 2`; only the digest
differs.

### 3.3 When a delegated decision counts

Under version 3 with `count_delegated_decisions: true`, a decision carrying
no delegation is counted exactly as under version 2 (161 rules 1 to 3). A
decision carrying a delegation (its `via`, spec 151's type, the
`Decision.delegation` spec 161 already gives the evaluator) is counted by
`approver-is-submitter`, `approval-count` and every other counting check
only when all of these hold; any that fails, or whose input is absent or
unreadable, counts it as no decision, refusing nothing by itself (161
section 3.4):

1. **Its act.** It is a `review.decide` or `run.decide` (021 section 3.8)
   whose subject carries `submission` equal to the digest of the
   `revision.registered` record being evaluated: 161 rule 2, unchanged.
   Platform 009's `run.decide` subject carries no `submission` today, so a
   delegated `run.decide` counts as none until the platform amends 009 and
   017 B-6 to give it one; its `tree` and `acceptance_digest` do not stand
   in.
2. **The authoring attempt is named.** The registration carries `via`, and
   its `execution` names `run` and `attempt`: that attempt is the authoring
   attempt. A direct submission names none, so a delegated decision on it
   counts as none (section 5).
3. **Not self-made.** The decision's own `via.execution` does not name the
   authoring attempt, and its `via.delegation` is not the submission's.
4. **The chain is rooted in the owner's pinned key set.** The decision
   carries the chain verification the platform recorded (section 3.5), and
   the key it names as the chain's root is an owner root of the root set the
   operator pinned (spec 035 section 3.6), eligible at the decision's time;
   never a key the bundle or the cell supplies, never an issuer, host or
   commit-signing key. The chain's depth is 1, an owner root granting one
   delegation (section 5); a deeper chain counts as none.
5. **The root is a human.** The delegation's `delegation.granted` fact (153
   section 3.5) is in the bundle and verified, its `sub` is the decision's
   principal, and that principal is of kind `human`; `runner`, `service`,
   and the historical `agent` and `org` (specs 151, 152) never root one.
6. **Unexpired and unrevoked.** The decision's time is at or before the
   grant's `notAfter`, and the bundle carries no verified
   `delegation.revoked` fact for the delegation, whatever that fact's time
   (section 5): a revocation after a valid decision still counts it as
   none. The platform records its online revocation check at decision time;
   a revocation the bundle lacks is reported unseen.
7. **Independent evidence.** Section 3.4 holds for the candidate.

161 rule 1 (`passkey` or `idp`) is not asked of the delegated decision,
which no person confirmed; condition 4 stands in its place. The grant's own
act, named by its `actRef`, must meet the stricter half of it: that act is
in the bundle, verified, and a `passkey` human act, or the decision counts as
none (section 5). A grant whose act is `idp`-assured is recorded and shown,
and a decision under it counts as none: at `idp` assurance a compromise of
the identity provider alone could mint the grant, which platform 021 B-7
exists to prevent by rooting the chain in the owner's passkey-confirmed act
verified from pinned keys.

**Self-approval.** A delegated decision's principal is the human the chain
roots. Where that is the submitting `sub` and `approver_may_not_be_submitter`
is `true`, it is refused `approver-is-submitter` whatever
`delegator_may_approve` says: that member lifts only the human's own act
(161 section 3.5), never an agent acting for the same human (169 section 6
item 8). Under `approvers_distinct`, delegated decisions rooted by one
human are one approver.

### 3.4 The evidence of independence

021 B-4's evidence, read from records and never from the decision:

1. **What.** The acceptance in force for the candidate tree (specs 082 and
   107), whose word is `accepted`, and at least one judge record naming that
   acceptance's digest whose verdict is in force under 082 and is
   `no-findings`. Any judge record bound to the same acceptance and in force
   with `findings` bars the decision: it counts as none, which refuses
   nothing by itself (161). A `no-verdict` neither counts nor bars. The
   counts are fixed here, not by policy.
2. **Bound to the candidate.** The candidate digest is the registration's
   `tree` member, the git tree id with its format (platform 005's
   `revision.registered`). Each evidence record's candidate tree equals it,
   format included. A registration with `tree: null` names no candidate, so
   a delegated decision on it counts as none. The decision is bound to the
   registration by condition 1, so decision, registration and evidence meet
   on one tree.
3. **From other sessions, established from records.** Each record names the
   session that produced it: host, run, attempt and the provider's session
   identity (082 section 3.3). The authoring attempt's session identity is
   read from that attempt's own signed record, named by `via.execution`,
   never from the evidence record's statement of it. Each evidence session
   identity must differ from it, and neither may be absent: as 082 says, an
   unrecorded identity establishes no independence. When the policy's
   `critical_decision_kinds` names the decision's kind, each judge record
   must also come from a host other than the authoring attempt's, or from
   the cell (platform 021 O-12, which names the judges' records); the
   acceptance record, and every record for a kind the list does not name,
   may come from the authoring host in another session.

   **The residual, accepted by the owner (section 5).** For a kind the
   policy does not mark critical, a compromised authoring host can produce
   the acceptance and judge records itself, in other sessions, and a
   delegated decision then counts on evidence no other host saw. The owner
   accepted this on 2026-12-18 (platform 021 O-12) so that an owner with
   one host can count a delegated decision; an operator who will not accept
   it names the kind in `critical_decision_kinds`. Each counted delegated
   decision records whether its evidence shared the authoring host, so the
   residual is visible where it was relied on (section 2).
4. **Signed.** A record that names a host is signed by that host's enrolled
   key; only a record the cell itself produced may be signed by the issuer
   alone, as platform 021 B-4 and B-7 item 4 state (section 5). The two
   forms:
   - **an enrolled host key:** spec 127's verifier answers `signature`
     `pass` and `issuerTrust` `pass` against a version 3 root set, so the key
     is enrolled by an owner root for the host id the record names, within
     its window and unrevoked at the record's time; `self-anchored`,
     `no-root-set` and every `fail` row of 127 section 3.6 do not qualify;
   - **the issuer:** the entry's hash and signature verify under spec 038
     section 3.6 rule 3 against the pinned root set.

   A commit-signing key (spec 150) and an owner root never sign evidence.

### 3.5 Where the chain is verified

The envelope verifies no chain (151 I-1, 153 I-1), and the bundle carries
none (153 section 3.1 rule 3). The platform verifies the chain when it
accepts the decision (021 B-7) and records, signed by the issuer with the
decision, the chain's digest, its depth and the key id of its root. The
bundle reader takes that record as the fact, as 153 takes `via`, checks the
root key against the pinned root set itself (condition 4), and reports that
it re-verified no chain. A decision without that record counts as none.

### 3.6 The bundle reader

Spec 153 section 3.2 makes `via` on a human-act record a divergence, and its
2026-12-17 entry says a decision read from a bundle carries no delegation.
Under a bundle whose pinned policy is version 3 with the switch on, the
reader instead reads a decision's `via` as 151's type, read as 161 section
5 (2026-12-16) reads a decision's delegation, and supplies the evaluator the
delegation, section 3.5's record, the grant and any revocation, the
authoring attempt's record and the evidence records with the verdicts of
section 3.4 rule 4. A malformed `via` stays a divergence. Under every other
policy section 3.2 of 153 holds as written. A bundle that lacks any input
is no divergence; the decision counts as none.

### 3.7 What does not change

161 rules 1 and 2 for every undelegated decision, and rule 3 under versions
1 and 2 and version 3 switched off; every version 1 and 2 evaluation;
`delegator_may_approve` and 161's truth table; hash-pinning and the
`statecraft/policy-eval/v1` claim; the envelope's purity (no file, clock,
entropy, network, chain verifier or dependency; time is the record's, as
127 reads it). Nothing here admits a delegated submission on the platform
(017 B-3).

### 3.8 Reader compatibility, and who does what

| Reader | Version 3 policy |
|---|---|
| built from spec 161 | refused when read, naming version 3; it reads only 1 and 2 |
| built before spec 161 | reads it as version 1; held off by the order of the move (161 section 5, item 3) |
| built from this spec | versions 1 and 2 evaluated unchanged, version 3 as above |

**The envelope crate:** the member, the version reading, the typed inputs,
sections 3.3 and 3.4, and section 3.6's reader. **The platform:** the
delegated decision record and its `via`, the chain verification and its
signed record, the evidence records and their signatures in the bundle, the
online revocation check, its envelope pin, and moving no repository to
version 3 before that pin and the CLI release reading its bundles carry
this spec (004 B-13).

## 4. Out of scope

The chain's encoding and verifier (021 B-7), 017 B-5's amendment (021's),
ci-gate's handling of a delegated owner act (169 section 6 item 8), and
submitting or running under a delegation (spec 154).

## 5. Resolved decisions

**2026-12-18 (owner's direction, relayed for the owner): a version after 2
counts a delegated decision under two conditions.** Platform spec 021,
approved on 2026-12-18, requests in its section 3.8 a new admission policy
version after 2 in which a delegated `review.decide` or `run.decide` counts
only with 021 B-4's evidence of independence (acceptance and judge records
for the same candidate digest, from sessions other than the authoring
attempt, signed by an enrolled host key or the issuer) and a chain verified
from the owner's pinned key set (021 B-7). Earlier versions keep rule 3; a
v2-only reader refuses v3; a v2 policy under a v3 reader still counts no
delegated decision; until v3 exists a delegated decision confers nothing,
the intended fail-closed state. Choices below that are section 6's.

**2026-12-18 (platform answer to item 9, relayed).** The candidate digest is platform
005's `revision.registered` `tree`, format included, and `tree: null` names
no candidate. The evidence is the acceptance in force for that tree with
`accepted` and at least one in-force judge naming it; an in-force `findings`
bars, a `no-verdict` neither counts nor bars, and the counts are the spec's,
not the policy's. Platform 009's `run.decide` has no `submission`, so a delegated land
decision confers nothing (section 3.3 condition 1).

**2026-12-18 (owner's decision, platform 021 O-12, relayed): the host
requirement is a policy input.** For delegated acts of kinds the policy
marks critical, the judges' records come from a host other than the
authoring one, or from the cell; elsewhere same-host evidence is accepted as
the stated residual. A blanket distinct-host rule would leave an owner with
one host, the common case, unable to count a delegated decision. Section 3.4
condition 3 reads `critical_decision_kinds` (section 3.1).

**2026-12-19 (owner's decision): the open items as recommended.** Former
section 6 items 1 to 8; item 9 was answered by the platform (above). Item
1: the member is `count_delegated_decisions`, a `bool` off by default, so
version 3 with it off evaluates as version 2 and turning it on is a separate
policy change under 004 B-13. Item 2: the chain's depth is 1, an owner root
granting one delegation, so a delegate cannot extend its own authority.
Item 3: the default `critical_decision_kinds` is empty, so a one-host owner
can count a delegated decision until a kind is marked critical. Item 4: a
record that names a host needs that host's enrolled key, and the issuer
alone suffices only for a record the cell produced. Item 5: any verified
`delegation.revoked` fact in the bundle counts the decision as none,
whatever its time, and the platform records its online check at decision
time. Item 6: a delegated decision on a direct submission counts as none.
Item 7: `hosted decision` shows each delegated decision's counted state and
failing condition, in `--json` too, so the implementing change also extends
`crates/statecraft-cli/` (section 2). Item 8: the grant's own act must be a
`passkey` human act in the bundle; an `idp`-assured grant is recorded and a
decision under it counts as none (section 3.3). The draft recommended
`passkey` or `idp`; the owner's ratification takes the passkey-only form,
which platform 021 B-7 requires, so a compromised identity provider alone
cannot make a delegated decision count.

**2026-12-19 (aligned to platform 021 as of its commit 445c907).** Platform
021's 2026-12-19 entry wrote this spec's item 9 answers into its B-4 and
narrowed B-7 item 4 from "by its host key or the issuer" to item 4's
recommendation, so item 4's option (a) no longer reads "as 021 says"; the
two now agree. Platform 021 O-12 names the judges' records for the
distinct-host rule; this draft had applied it to every evidence record, so
section 3.4 rule 3, R-4 and V-1 now ask it of each judge record only, and
the acceptance record may come from the authoring host in another session
for every kind.

**2026-12-19 (implementation): the policy and the evaluator, built; the
reader, the CLI and the root check held.** `critical_decision_kinds` is a
typed `DecisionKind` list, and `AdmissionPolicy::version` also refuses one
built in code unsorted or repeating. Its words are platform 009's dotted act
kinds, which spec 006's kebab-case rule cannot spell, so they are written by
hand rather than renamed, and no naming exemption is added. The evidence reaches the evaluator as
`DelegatedEvidence` through `evaluate_with` and `evaluate_traced_with`;
`evaluate` and `evaluate_traced` pass none, so every existing caller is
unchanged and counts no delegated decision. Signatures arrive as the
reader's verdict per record (`RecordSigner`), so the evaluator verifies
nothing. `assess` names the first failing condition and reason and whether
the evidence shared the authoring host, for item 7. Every in-force
`no-findings` judge record bound to the acceptance must qualify, not only
one. Condition 4's root check refuses every decision, reason
`root-check-not-built`, checked last so the other conditions report their
own failure: the platform's chain roots at the owner's passkey credential,
not a key of the offline root set, and which set `root` is read against is
the owner's to settle. Spec 161's tests that a version 3 policy is refused
now use version 4. Section 3.6's reader and item 7's `hosted decision` wait
on the platform's bundle carriage of these inputs.

**2027-01-01 (implementation): the reader supplies each delegated decision's own
records.** Under version 3 with the switch on, and once the bundle is whole by
spec 190, the reader hands the evaluator what conditions 1 to 6 of section 3.3
read:

- the registration's `tree`, and whether it names a `base`;
- the cell's record of the chain, with its root read as the passkey credential
  whose assertion over the grant's act verified, when the record names that one;
- the grant, and its own act when that act's record checks under the pinned root
  set and names the grant's tenant: its actor, assurance and delegate;
- whether the bundle carries a revocation of the delegation;
- the decision's time, which is its attestation's. That is the cell's, and not
  before the act's own, so a grant that ended between the two counts as ended.

A decision with `via` is bound to the registration by the delegate's own act
alone: one a delegate's signature confirmed, whose role names the delegation and
the chain that `via` names. Any other act leaves it unbound. Cost: the envelope
takes the cell's word that this signature verified, as section 3.5 has it for the
chain.

Each delegated approval's count, and the first condition it fails, is in the
verification's result; `hosted decision` does not show it yet.

Not supplied by this change: the evidence of section 3.4 and the owner key set of spec 179.
So every delegated decision counts as none at the latest by condition 7, and spec
179's hold stands behind it. The dry run of spec 049 pins no root set, so it
supplies none of this.

**2027-01-02 (implementation): the reader supplies the acceptance and the judge
records.** They are read from the host records the bundle carries of the attempt
the registration names, each with the host whose enrolled key signed it, or the
reason none qualifies. For a key enrolled by act that is spec 204 section 3.5's
answer.

- **The acceptance in force** is the last in the bundle, by the record's id and by
  its time. Where the two disagree, or two share a time, none is supplied.
- **A verdict is in force** when it names that acceptance, by the digest of its
  payload, and the same commit. `findings` are in force for the commit under any
  acceptance of it (spec 082 section 3.5), though rule 1 reads only those under the
  acceptance in force. A verdict names a commit and no tree, so its tree is that
  acceptance's. An unknown word is read as `findings`, an empty session as none.
- **The object format** of a tree is told by its length, since a run's record
  writes the id alone.
- **What is erased or does not read** may have been a judge's findings. With one such
  run record in the bundle, an artifact whose kind nothing states any more, or an
  erased fact, neither acceptance nor judge is supplied. Cost: every delegated
  decision of that bundle then counts as none.
- An acceptance names no session and none is supplied for it. By rule 3 as it
  stands a decision resting on one counts as none.

Not seen here: a record the host withheld, and an acceptance of the attempt that was
sent for another revision, as one that names no candidate is. No record the cell
itself produced is read, since none has a form yet. Not supplied yet: the authoring
attempt's own record and the owner key set, so every delegated decision still counts
as none.

## 6. Open for the owner

Each item was closed by the owner on 2026-12-19 (section 5) as its
recommendation read, or by the platform's answer of 2026-12-18; each is kept
as a numbered item so references to it hold.

1. **The member and its default.** Closed: `count_delegated_decisions`,
   off by default.
2. **Maximum chain depth.** Closed: 1.
3. **Distinct hosts or distinct sessions.** Closed as platform 021 O-12,
   with the default `critical_decision_kinds` empty.
4. **Whether the issuer's signature alone suffices.** Closed: only for a
   record the cell produced.
5. **Learning revocation offline.** Closed: any verified
   `delegation.revoked` fact in the bundle counts the decision as none.
6. **A delegated decision on a direct submission.** Closed: it counts as
   none.
7. **What `hosted decision` shows.** Closed: each delegated decision's
   counted state and failing condition, in `--json` too.
8. **The grant's own act.** Closed: it must be a `passkey` human act in
   the bundle; an `idp`-assured grant is recorded and counts as none.
9. **What 021 left unstated.** Answered by the platform on 2026-12-18
   (section 5) and stated in sections 3.3 and 3.4.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --test admission_policy_v3
cargo test -p statecraft-envelope --locked --test admission_policy_v2
cargo test -p statecraft-envelope --locked --test decision_bundle delegated_decision_
cargo test -p statecraft-envelope --locked --test admission_differential
cargo test -p statecraft-envelope --locked --test cli_compat
cargo test -p statecraft-envelope --locked --test vectors
```
