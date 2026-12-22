---
id: "184-delegated-decision-names-delegate"
title: "A delegated decision's record names the delegate, and the self-approval rule and the distinct-approver count apply to the person who made the grant, read from the carried grant act"
status: draft
implementation: pending
created: "2026-12-22"
summary: >
  Amends specs 170 and 153. Spec 170 section 3.3 takes a delegated
  decision's principal to be the human who granted the delegation. Platform
  spec 021 B-3 has the record name the delegate, and the owner's decision of
  2026-12-22 keeps it. This spec rewrites condition 5 and the self-approval
  paragraph over the grantor, read from the grant's own act, and lets the
  bundle reader accept a decision's via under a delegate. It also counts a
  delegated decision as none on a registration that names no base, when the
  deciding key is the registering host's, and when the delegate registered
  the revision itself; all three are open. The platform refuses a delegated
  decision until version 3 is switched on, so none exists before then.
amends:
  - "170-admission-policy-v3"
  - "153-offline-reader-via"
depends_on:
  - "151-envelope-delegation-via"
  - "153-offline-reader-via"
  - "161-admission-policy-v2"
  - "170-admission-policy-v3"
  - "179-delegation-chain-root"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Spec 170 section 3.3 condition 5 is replaced by section 3.1's text: the decision's principal is the delegate, of kind service or runner; the grantor is the human actor of the grant's own act, which the delegation.granted fact names by actRef and which is in the bundle and verified; the fact's sub equals that actor; anything else counts the decision as none, and the grantor is never read from the decision."
    anchor: "3-1-condition-5"
  - id: "R-2"
    kind: requirement
    text: "Spec 170 section 3.3's self-approval paragraph is replaced by section 3.2's text: for a delegated decision that meets every condition, approver-is-submitter, the submitter's exclusion from approval-count and approvers_distinct all read the grantor and never the delegate, whatever delegator_may_approve says; delegated decisions under one grantor, and that grantor's own counted decision, are one distinct approver."
    anchor: "3-2-self-approval-and-distinct-approvers"
  - id: "R-3"
    kind: requirement
    text: "Under a pinned policy of version 3 with count_delegated_decisions true, the bundle reader accepts via on a decision whose principal is not human, and supplies the evaluator the grant act's actor and assurance; via on a decision under any other pinned policy, and via under a non-human actor on any other record, stay the divergences spec 153 section 3.2 makes them."
    anchor: "3-3-the-bundle-reader"
  - id: "R-4"
    kind: requirement
    text: "Spec 170 section 3.3 condition 2 also requires the registration to name a `base`: one whose `base` is null, absent or unreadable names no authoring attempt, and a delegated decision on it counts as none; a decision carrying no delegation is not affected."
    anchor: "3-5-condition-2-a-registration-without-a-base"
  - id: "R-5"
    kind: requirement
    text: "Spec 170 section 3.3 condition 3 also requires that the key that decided is not the host key the revision was registered under: the key id of the grant act's `delegate.key`, the BLAKE3-256 of its 32 bytes, differs from the registration's `via.execution.hostKey`; equal key ids count the decision as none, and so does either member absent or not 64 lowercase hexadecimal digits."
    anchor: "3-6-condition-3-the-deciding-key-is-not-the-registering-host-key"
  - id: "R-6"
    kind: requirement
    text: "Spec 170 section 3.3 condition 3 also requires that the delegate did not register the revision: the identifier of the decision's principal differs from the registration's `registeredBy`, compared as text and without regard to the kind either record gives; equal identifiers count the decision as none, and so does either one absent or empty."
    anchor: "3-7-condition-3-the-delegate-did-not-register-the-revision"
  - id: "V-1"
    kind: verification
    text: "From a fixture in which a decision by a runner delegate counts because a third person granted it: with the submitter as grantor and approver_may_not_be_submitter true, it is refused approver-is-submitter and adds nothing to approval-count, with delegator_may_approve false and true; two delegates under one grantor, and one delegate beside the grantor's own decision, are one approver under approvers_distinct, and two delegates under two grantors are two; a human, agent or org principal, a non-human grantor, an absent grant act, and a grant fact whose sub is not the act's actor each count as none; the counting fixture's registration names a base, and the same decision on a delegated registration whose base is null, and on one with no base member, counts as none, while an undelegated decision on either counts as before; the same decision counts as none when the registration's hostKey is the key id of the grant's delegate.key, and when either is absent, is upper case or has another length, the equal case being built from the key's id so that comparing the two members as text fails the test; the same decision counts as none when the registration's registeredBy is the delegate's own identifier, on a registration that meets condition 2 so that no other condition stops it, whether the submitter's kind is supplied as human or as the delegate's own, and when registeredBy is absent; and a bundle with via on a decision diverges under versions 1 and 2 and under version 3 switched off."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/admission.rs"
      - "crates/statecraft-envelope/src/bundle.rs"
      - "crates/statecraft-envelope/tests/admission_policy_v3.rs"
      - "crates/statecraft-envelope/tests/decision_bundle.rs"
---

# 184: A delegated decision names the delegate

## 1. Purpose

Spec 170 section 3.3 condition 5 requires a grant's `sub` to be "the
decision's principal", and its self-approval paragraph says that principal
"is the human the chain roots". Platform spec 021 B-3 says otherwise: the
record names the delegate, which never appears as the owner. Under 170 as
written no such record counts. Dropping the comparison alone would be worse:
the self-approval rule would compare the submitter with an agent and never
match, so a person could approve their own work through a delegate.

## 2. Territory

This spec establishes no file. The implementing change edits
`crates/statecraft-envelope/`, declaring the additive `extends` edge spec 170
section 2 names.

## 3. Behavior

"Delegate" is the principal the decision's record names. "Grantor" is the
person who made the grant.

### 3.1 Condition 5

Condition 5 of spec 170 section 3.3 reads:

> 5. **The record names the delegate, and a human made the grant.** The
>    decision's principal is the delegate, of kind `service` or `runner`
>    (platform 021 B-3). The delegation's `delegation.granted` fact (153
>    section 3.5) is in the bundle and verified, and so is the grant's own
>    act, named by its `actRef`. The grantor is that act's actor: it is of
>    kind `human`, and the fact's `sub` is that actor. `runner`, `service`,
>    and the historical `agent` and `org` (specs 151, 152) never make a
>    grant. The grantor is never read from the decision.

The passkey-only rule for the grant's own act is unchanged.

### 3.2 Self-approval and distinct approvers

The self-approval paragraph of spec 170 section 3.3 reads:

> **Self-approval.** For a delegated decision that meets every condition
> above, the self-approval rule applies to the grantor, read from the carried
> grant act, and never to the delegate the record names. Where the grantor is
> the submitting `sub` and `approver_may_not_be_submitter` is `true`, it is
> refused `approver-is-submitter` and adds nothing to `approval-count`,
> whatever `delegator_may_approve` says: that member lifts only the human's
> own act (161 section 3.5), never an agent acting for the same human (169
> section 6 item 8). Under `approvers_distinct` a delegated decision counts
> as its grantor: decisions under one grantor are one approver, whichever
> delegates made them, and one with the grantor's own counted decision.

The count's intent is 170's: "delegated decisions rooted by one human are one
approver". Counting delegates instead would let one person reach any
`min_approvals` by enrolling more of them. That the grantor's own decision
joins the same approver is what the evaluator does today, while both name one
principal; it is stated so that naming the delegate does not change it.

### 3.3 The bundle reader

Spec 170 section 3.6 has the reader read a decision's `via` under version 3
with the switch on. Two things follow from naming the delegate:

- Spec 153 section 3.2 makes `via` under an actor who is not human a
  divergence. Under that policy, and for a decision only, it is not one: the
  delegate is that actor. A decision carrying `via` whose principal is human
  counts as none by condition 5.
- The reader supplies the actor of the grant's own act with its assurance,
  beside the fact's `sub`, so the evaluator can compare them.

Which policy applies is the operator's pinned one, never one the bundle
names as its own.

### 3.4 No delegated decision before version 3

By the owner's decision of 2026-12-22 the platform refuses a delegated
decision until policy version 3 is switched on, and records none uncounted.
"Switched on" is read here as version 3 with `count_delegated_decisions`
true, since version 3 with it false counts none.

Spec 153 section 3.2 and spec 170 section 3.6 therefore read correctly as
they stand outside that policy: a `via` on a decision there is a record the
platform never writes, so it is a divergence and not merely uncounted. Once
the switch is on, a recorded decision that fails a condition still counts as
none, as spec 170 has it.

### 3.5 Condition 2: a registration without a base

Condition 2 of spec 170 section 3.3 reads:

> 2. **The authoring attempt is named.** The registration carries `via`, its
>    `execution` names `run` and `attempt`, and it names a `base`: that
>    attempt is the authoring attempt. A direct submission names none, and
>    neither does a registration whose `base` is `null`, absent or
>    unreadable, so a delegated decision on either counts as none (section
>    5).

`via` says who submitted a commit. An attempt's own records are submitted
against its base, a commit it did not make, and draft 154 section 3.7 has the
attempt register that base under its own chain, naming no `base`. Without
this condition the evaluator would take that attempt as the author of the
base, and check independence from the wrong session.

- **`null` is the usual form.** The platform writes `base: null` in the
  `revision.registered` fact when the request had no such member. The
  envelope's validator does not require the key, so an absent one reads the
  same.
- **A direct registration may lack `base` too,** and often does: a base
  registered by a person, or a receipt that names none. It carries no `via`,
  so it already names no authoring attempt, and nothing changes for it. No
  rule here reads a missing `base` as a statement about who wrote the
  commit, or as a mark that the commit is a base.
- **Leaving `base` out gains nothing,** since the decision then counts as
  none. A false `base` is the same false statement a host can make today.

### 3.6 Condition 3: the deciding key is not the registering host key

Condition 3 of spec 170 section 3.3 gains, at its end:

> The key that decided is not the host key the revision was registered
> under. The key id of the grant act's `delegate.key`, the BLAKE3-256 of its
> 32 bytes, is not equal to the registration's `via.execution.hostKey`. When
> the two are equal, or either is absent or not 64 lowercase hexadecimal
> digits, the decision counts as none.

**The two are not the same encoding.** `delegate.key` is the Ed25519 public
key itself, as 64 lowercase hex digits (platform draft amendment of its spec
018 section 3.1). `hostKey` is a key id, the hash of a public key, also 64
lowercase hex digits (platform 019 section 5; the envelope's `KeyId::of`).
Comparing them as text would never find them equal and would pass every
decision, so the key id is computed first. Spec 151's type accepts any text
as `hostKey`, so its form is checked here.

**Why here, when the platform checks it too.** Its draft refuses a grant
whose key the root set already holds in any role. It does not look again when
a delegate's key is enrolled as a host key after the grant.

**Why nothing wider is compared.** A registration under a delegation names a
person and a host, never a delegate: a host is never a principal and appears
only in an Execution block (platform 017 section 3.1). And in that draft a
grant holds act operations or submission operations, never both, so one
grant cannot both register a revision and decide on it.

**The residual, not closed.** One machine, or one operator, may hold a host
key and a separate delegate key. No comparison of ids or keys shows it. Nor
does this rule find a decision by another key of the same host, such as one
it held before a rotation. What stands against it is condition 7's
independent evidence and, for a kind the policy marks critical, judge
records from another host or the cell.

The key is read from the carried grant act. No grant names one on the
platform's main branch today, so until that text is merged every delegated
decision counts as none by this condition.

### 3.7 Condition 3: the delegate did not register the revision

Condition 3 of spec 170 section 3.3 gains, after section 3.6's text:

> The delegate did not register the revision. The identifier of the
> decision's principal is not the registration's `registeredBy`, whatever
> kind either record gives. When the two are equal, or either is absent or
> empty, the decision counts as none.

Section 3.2 compares the submitter with the grantor and never with the
delegate. So where a machine registers a revision directly and then approves
it as a delegate, only condition 2 stops it, by finding no `via`. This is
the second barrier.

**The two are one identifier.** By section 3.1 the decision's principal is
the delegate, and its identifier is the claim's `reviewer.id`: in the
platform's drafts the `sub` of the delegate's own principal record, which is
also the act's `actor.sub`. `registeredBy` is the `sub` of the caller that
registered the revision (platform spec 005 B-1). Both are text and are
compared exactly.

**The kind is left out on purpose.** `registeredBy` gives no kind, and the
bundle reader supplies `human` for it, so comparing whole principals would
never match a machine. A registration under a delegation names the grantor
there, whom section 3.2 compares, so this rule stops no honest delegate.

### 3.8 What the build must change

`Decision.reviewer` stays the principal the record names. In `admission.rs`:

1. `GrantRecord` carries the assurance of the grant's act and not its actor.
   It needs both.
2. `assess` requires a human `reviewer` equal to `grant.sub`. It must require
   a `service` or `runner` reviewer, a human actor and `grant.sub` equal to
   that actor.
3. `checks` builds the delegated approvers from `reviewer`. It must build
   them from the grantor, as a human principal, so `approver-is-submitter`,
   the submitter's exclusion and the distinct count all read it. **Changing
   item 2 without this one passes silently:** a grantor who is the submitter,
   with a delegate as reviewer, is admitted.

4. `assess` reads condition 2 from `via` alone. `DelegatedEvidence` carries the
   registration's `tree` and not its `base`; the reader must supply whether
   it names one, and the default must be that it does not. The delegated
   fixtures register with `base` null today and must name one to count.
5. `GrantRecord` carries no key. The reader must supply the grant act's
   `delegate.key`, and `assess` must compare its key id with the
   registration's `hostKey` as section 3.6 says, an absent key failing.
6. `assess` must compare `Decision.reviewer`'s identifier with the
   submitter's identifier alone, not the two principals. The reader already
   reports an admission as not reproduced when the revision names no
   `registeredBy`; that stays.
7. **The registering kind.** The bundle reader sets the submitter's kind to
   `human` in code, in the two places that read `registeredBy` (`bundle.rs`,
   lines 895 and 1297). The platform proposes an optional member on
   `revision.registered`, `registeredByKind`, written only for `service` or
   `runner`. The reader must read it: absent means `human`; an unknown word,
   and the member beside `via`, are refused. This comes before any delegated
   decision counts, and waits on platform text that is not merged. It is an
   honest label only: no rule here depends on it.

Every delegated decision is refused `root-check-not-built` until spec 179's
root check exists, so a test that expects a refusal proves nothing before
then. The build lands with or after that check, and each V-1 case starts from
a decision that counts.

## 4. Out of scope

- The platform's text and its refusal of a delegated decision before the
  switch.
- How the bundle lays out a decision's `via` and the grant's own act. The
  platform fixes it; the reader is built only against text on its main
  branch, and until then the grantor cannot be read and the decision counts
  as none.

## 5. Resolved decisions

**2026-12-22 (owner's decision): the record names the delegate.** Platform
021 B-3 stands, and spec 170 section 3.3 condition 5 and its self-approval
paragraph are amended to apply the self-approval rule to the person who made
the grant.

**2026-12-22 (owner's decision): refused until version 3 is switched on.** A
delegated decision is refused before then and is not recorded uncounted.

## 6. Open for the owner

1. **Whether version 1 should exclude a delegated decision.** The evaluator
   counts every approval under a version 1 policy, one carrying a delegation
   included, though platform 017 B-5 says no version may.
   (a) Add a guard: under version 1 a decision whose `delegation` is set
   counts as none, refusing nothing by itself. (b) Leave it.
   No bundle, old or hostile, reaches this today: the reader diverges on a
   decision's `via` and always supplies no delegation. What can reach it is a
   caller that fills `Decision` itself, or a fault in section 3.3's reader.
   Recommendation: (a). Every decision that can exist today has no
   delegation, so no version 1 result changes.
   Consequence: ratifying (a) adds `161-admission-policy-v2` to `amends`,
   since its section 3.4 has version 1 count decisions "as today", and
   restates the case in `tests/admission_policy_v2.rs` that says a delegation
   changes nothing. Limit: the guard cannot see a delegate's decision whose
   `via` was dropped; under version 1 it counts as an ordinary approval, so
   the platform must pass the delegation it recorded.
2. **What ties the delegate to the grant.** Platform 021 B-3 says the grant
   names the delegate's public key, but neither the grant act's subject
   (platform 018) nor the `delegation.granted` body (platform 019 B-1) has
   such a member. A cell that attached another person's grant to a decision
   would move the self-approval rule to the wrong person.
   (a) Rely on the platform's signed chain verification, as spec 170 section
   3.5 does. (b) Also require the carried grant act to name the delegate and
   compare it.
   Recommendation: (b), by a later spec once the platform's grant names it.
   Consequence: until then this spec requires only (a) for who the delegate
   is; (b) can only make fewer decisions count. Item 4 already needs the key
   the grant names, for another comparison.
3. **Whether a registration without `base` names an author.** Section 3.5 is
   written as recommended and is not decided.
   (a) It names none, and a delegated decision on it counts as none. (b)
   Leave condition 2 as it is, and never register a base under a delegation:
   a person's sign-in registers each one (draft 154 section 6 item 16).
   Recommendation: (a), as draft 154 and the platform's draft 028 (its O-15)
   recommend.
   Consequence: an unattended loop can submit an attempt's own records, which
   hold the author's session that spec 170 section 3.4 needs. Every delegated
   registration of finished work must name its `base`. Under (b) section 3.5,
   R-4, V-1's clause on a base and item 4 of section 3.8 go, and delegated
   decisions wait for a person at each new base.
4. **Whether the key that decides may be the registering host's.** Section
   3.6 is written as recommended and is not decided.
   (a) A delegated decision counts as none when the key id of the grant
   act's `delegate.key` equals the registration's `via.execution.hostKey`, or
   when either cannot be read. (b) Rely on the platform's check when the
   grant is made.
   Recommendation: (a), which the platform session proposed.
   Consequence: a delegate's key enrolled as a host key after the grant does
   not let that host approve what it registered. No delegated decision
   counts until the platform's grant names the delegate's key. The residual
   of section 3.6 stays under both. Under (b) section 3.6, R-5, V-1's clause
   on the two keys and item 5 of section 3.8 go.
5. **Whether a delegate may approve what it registered itself.** Section 3.7
   is written as recommended and is not decided.
   (a) A delegated decision counts as none when the delegate's identifier is
   the registration's `registeredBy`, whatever the kinds, or when either is
   absent. (b) Rely on condition 2, which counts as none every delegated
   decision on a direct registration.
   Recommendation: (a).
   Consequence: self-approval by a machine stays shut even if condition 2 is
   later relaxed for direct registrations. No new member is needed, and no
   decision that would count today is lost. Under (b) section 3.7, R-6,
   V-1's clause on `registeredBy` and item 6 of section 3.8 go.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --test admission_policy_v3
cargo test -p statecraft-envelope --locked --test decision_bundle
```
