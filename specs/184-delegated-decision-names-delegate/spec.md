---
id: "184-delegated-decision-names-delegate"
title: "A delegated decision's record names the delegate, and the self-approval rule and the distinct-approver count apply to the person who made the grant, read from the carried grant act"
status: approved
implementation: in-progress
created: "2026-12-22"
summary: >
  Amends specs 170, 153 and 161. Spec 170 section 3.3 takes a delegated
  decision's principal to be the human who granted the delegation. Platform
  spec 021 B-3 has the record name the delegate, and the owner's decision of
  2026-12-22 keeps it. This spec rewrites condition 5 and the self-approval
  paragraph over the grantor, read from the grant's own act, and lets the
  bundle reader accept a decision's via under a delegate. It also counts a
  delegated decision as none on a registration that names no base, when the
  deciding key is the registering host's, when the delegate registered the
  revision itself, when the grant's act does not name the delegate, and
  under policy version 1. The platform refuses a delegated
  decision until version 3 is switched on, so none exists before then.
amends:
  - "170-admission-policy-v3"
  - "153-offline-reader-via"
  - "161-admission-policy-v2"
extends:
  # Section 2: the evaluator's typed inputs and its conditions.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  # Section 3.10 item 7: the admission dry run reads the registrant's kind too.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "005-acceptance-and-evidence"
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
  - id: "R-7"
    kind: requirement
    text: "Spec 170 section 3.3 condition 5 also requires that the grant's own act names the delegate: the `sub` of the `delegate` member of its subject equals the identifier of the decision's principal, compared as text; a different one, and either one absent or empty, count the decision as none; no release counts a delegated decision before this check is built."
    anchor: "3-8-condition-5-the-grant-names-the-delegate"
  - id: "R-8"
    kind: requirement
    text: "Under policy version 1, an absent policy_version included, a decision that carries a delegation is counted as no decision by every check that counts decisions and refuses nothing by itself; a decision that carries none is counted as before, and so is every version 1 result over such decisions, whatever the submission's own delegation."
    anchor: "3-9-version-1-counts-no-delegated-decision"
  - id: "V-1"
    kind: verification
    text: "From a fixture in which a decision by a runner delegate counts because a third person granted it: with the submitter as grantor and approver_may_not_be_submitter true, it is refused approver-is-submitter and adds nothing to approval-count, with delegator_may_approve false and true; two delegates under one grantor, and one delegate beside the grantor's own decision, are one approver under approvers_distinct, and two delegates under two grantors are two; a human, agent or org principal, a non-human grantor, an absent grant act, and a grant fact whose sub is not the act's actor each count as none; the counting fixture's registration names a base, and the same decision on a delegated registration whose base is null, and on one with no base member, counts as none, while an undelegated decision on either counts as before; the same decision counts as none when the registration's hostKey is the key id of the grant's delegate.key, and when either is absent, is upper case or has another length, one case being a well-formed delegate.key beside a hostKey in upper case and one beside a hostKey of 63 digits, the equal case being built from the key's id so that comparing the two members as text fails the test; the same decision counts as none when the registration's registeredBy is the delegate's own identifier, on a registration that meets condition 2 so that no other condition stops it, whether the submitter's kind is supplied as human or as the delegate's own, and when registeredBy is absent; the same decision counts as none when the grant act's delegate names another sub, an empty one or none; under version 1, and with no policy_version, a decision carrying a delegation adds nothing to approval-count and the same decision without it counts as before; and a bundle with via on a decision diverges under versions 1 and 2 and under version 3 switched off."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/admission.rs"
      - "crates/statecraft-envelope/src/bundle.rs"
      - "crates/statecraft-envelope/tests/admission_policy_v2.rs"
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

### 3.8 Condition 5: the grant names the delegate

Condition 5 of spec 170 section 3.3, as section 3.1 has it, gains at its end:

> The grant's own act names the delegate: the `sub` of its subject's
> `delegate` member is the identifier of the decision's principal. When the
> two differ, or either is absent or empty, the decision counts as none.

Without this, a cell that attached another person's grant to a decision
would move the self-approval rule to the wrong person. The platform's draft
amendment of its spec 018 gives a grant for acts that member, `delegate:
{ sub, key }`; until it is merged every delegated decision counts as none by
this condition too.

**Built before anything counts.** Spec 179 section 3.2 holds every delegated
decision until the platform's record of the root is pinned. This check, and
the rest of this spec, are built before that hold is lifted, so version 3
switched on never counts a decision without them.

This compares names. That the delegate's key signed the decision is the
platform's check, which the evaluator takes from the recorded chain
verification (spec 170 section 3.5).

### 3.9 Version 1 counts no delegated decision

In spec 161 section 3.4, the sentence on version 1 reads:

> Under version 1 `submission` is absent (017 B-6) and decisions are counted
> as today, except that a decision carrying a delegation is counted as no
> decision (017 B-5), refusing nothing by itself.

Section 3.3 of that spec, and its R-3, speak of the submission's own
delegation, which still changes no version 1 check. Every decision that can
exist today carries no delegation, so no version 1 result changes: the bundle
reader diverges on a decision's `via` there. What this stops is a caller that
fills `Decision` itself, or a fault in section 3.3's reader. It cannot see a
delegate's decision whose `via` was dropped, which counts as an ordinary
approval; the platform must pass the delegation it recorded.

### 3.10 What the build must change

`Decision.reviewer` stays the principal the record names. In `admission.rs`:

1. `GrantRecord` carries the assurance of the grant's act and not its actor.
   It needs both, and the `sub` of the act's `delegate` for section 3.8.
2. `assess` requires a human `reviewer` equal to `grant.sub`. It must require
   a `service` or `runner` reviewer, a human actor and `grant.sub` equal to
   that actor.
3. `checks` builds the delegated approvers from `reviewer`. It must build
   them from the grantor, as a human principal, so `approver-is-submitter`,
   the submitter's exclusion and the distinct count all read it. **Changing
   item 2 without this one passes silently:** a grantor who is the submitter,
   with a delegate as reviewer, is admitted. V-1's first case is the test
   that proves it: that same pair must be refused `approver-is-submitter`.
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
8. The counting checks take every approval under version 1. They must leave
   out one whose `delegation` is set. The case in `admission_policy_v2.rs`
   that says a delegation changes nothing under version 1 is restated.

Every delegated decision is refused `root-record-not-pinned` today (spec 179
section 3.2), so a test that expects only a refusal proves nothing. Each
version 3 case of V-1 starts from a decision that fails no other condition and
asserts the reason of the one it changes.

## 4. Out of scope

- The platform's text and its refusal of a delegated decision before the
  switch.
- How the bundle lays out a decision's `via` and the grant's own act, which
  platform spec 005 B-4 fixes, and the grant's `delegate` member, which is not
  on the platform's main branch yet. The reader is built only against text
  that is; what it cannot read counts the decision as none.

## 5. Resolved decisions

**2026-12-22 (owner's decision): the record names the delegate.** Platform
021 B-3 stands, and spec 170 section 3.3 condition 5 and its self-approval
paragraph are amended to apply the self-approval rule to the person who made
the grant.

**2026-12-22 (owner's decision): refused until version 3 is switched on.** A
delegated decision is refused before then and is not recorded uncounted.

**2026-12-23 (owner's decision, item 127, "as recommended"): former section 6
items 1 to 5.** No; yes, before version 3 can be switched on; no; no; no.
Every one only tightens what counts.

1. Version 1 counts no decision that carries a delegation (section 3.9), so
   spec 161 is amended.
2. The grant's act must name the delegate, and the check is required before
   version 3 can be switched on, not by a later spec (section 3.8).
3. A registration without a `base` names no authoring attempt (section 3.5).
4. The deciding key may not be the registering host's (section 3.6).
5. A delegate may not approve what it registered itself (section 3.7).

**2026-12-23 (implementation): the evaluator first.** Items 1 to 6 and 8 of
section 3.10 are built in `admission.rs`: each condition, with a word for each
way it fails, and the counting by grantor. The bundle reader is not. Spec 170
section 3.6's reader does not exist yet, so section 3.3 has nothing to amend,
and item 7 waits on platform text. Until then the reader diverges on every
decision's `via`, under every policy.

No public call counts a delegated decision while spec 179's hold stands. The
cases of V-1 that need one that counts are therefore unit tests in
`admission.rs`, over the same checks with that hold alone left out.

**2027-01-01 (implementation): the reader accepts the delegate, and reads the
registrant's kind.** Section 3.3's first point and section 3.10 item 7 are built.
- Under version 3 with the switch on, a decision that carries `via` is read
  whatever kind its reviewer is. One that is no `service` or `runner` counts as
  none, by condition 5, and fails no bundle.
- Item 7's text is on the platform's main branch, in its spec 005 B-1 and R-26 at
  `aaa531e5763999611063208c18cafe2c294034a1`, so item 7 waits for nothing. Every reader
  of a registration uses the kind, the dry run of spec 049 included: one line of
  `crates/statecraft-cli/`, which section 2 does not name.
- The registrant is then compared with an approver by kind and id together, as the
  platform's own evaluation compares them. A machine that registered a revision is
  the submitter of that revision, and not a person of the same id.

No decision counts that did not count before: the reader does not hand the
evaluator the evidence yet, and spec 179's hold stands. Section 3.3's second
point, the grant's own act for the evaluator, comes with spec 170's reader.

## 6. Open for the owner

Nothing.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --test admission_policy_v2
cargo test -p statecraft-envelope --locked --test admission_policy_v3
cargo test -p statecraft-envelope --locked --test decision_bundle
```
