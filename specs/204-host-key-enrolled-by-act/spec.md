---
id: "204-host-key-enrolled-by-act"
title: "The bundle reader judges a host record under a key that a tenant owner enrolled by an act"
status: approved
implementation: in-progress
created: "2026-12-28"
summary: >
  Amends specs 038, 127 and 170. Spec 127 trusts a host key only when an owner
  root enrols it in a root set. The platform now also lets an owner of a tenant
  enrol one by a confirmed act, and a decision bundle carries the proof in a
  member named host_keys. The reader ignores that member. This spec makes it
  check the member, judge the host records the bundle carries under both kinds
  of enrolment, and report each one. What the reader cannot show reads unknown
  and never pass.
amends:
  - "038-hosted-client"
  - "127-host-signing-key"
  - "170-admission-policy-v3"
depends_on:
  - "005-acceptance-and-evidence"
  - "038-hosted-client"
  - "121-host-mode-and-hub-login"
  - "127-host-signing-key"
  - "170-admission-policy-v3"
  - "179-delegation-chain-root"
  - "190-delegated-bundle-reader"
  - "203-tombstone-decides-erasure"
extends:
  # The bundle reader, the judgement, the vector and their tests.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  # The option, the report and their tests.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "A bundle that carries host_keys fails whole unless the member's run of the platform scope verifies as the run of delegations does, each fact in it is a host-key fact of one tenant and the payload of an entry of the run, each revocation is of a key whose enrolment it carries, and each enrolment's act record is carried whole or has each missing part named by a carried tombstone of the run, with nothing else beside them."
    anchor: "3-2-what-fails-the-bundle-whole"
  - id: "R-2"
    kind: requirement
    text: "An enrolment by act counts only when the record of its act verifies under the pinned root set by spec 121's check, the act is a host.key-enrol of the same tenant, host, key and window as the fact, its assurance is passkey or idp, its tenant is the one the caller names, and the pinned root set does not name the key; in every other case the key reads as if the act did not exist."
    anchor: "3-3-when-an-enrolment-counts"
  - id: "R-3"
    kind: requirement
    text: "A host record signed by a key whose enrolment by act counts is judged by section 3.4's table, in its order, from the record's own time and from the two times the issuer signs, that of the revocation's entry and that of the record's artifact attestation."
    anchor: "3-4-how-a-record-is-judged"
  - id: "R-4"
    kind: requirement
    text: "A record signed by a key enrolled by act is evidence for a delegated decision only when its judgement passes, the act's assurance is passkey, and no carried fact revokes the key, whatever that fact's since."
    anchor: "3-5-evidence-for-a-delegated-decision"
  - id: "R-5"
    kind: requirement
    text: "hosted decision reports each host record of the bundle with its signature, issuerTrust, reason, anchor and use as evidence, and says so where the bundle does not carry the record's bytes; no host record's judgement changes whether the bundle verifies."
    anchor: "3-6-what-hosted-decision-reports"
  - id: "I-1"
    kind: invariant
    text: "Without host_keys every existing member of the report is as before; a key a root set enrols is judged as spec 127 judges it; and no decision counts that did not count before this spec while spec 179's hold stands."
    anchor: "3-7-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "The platform's vector file, copied unchanged and checked against section 3.1's digest: each of its ten whole cases gives the reading it names, with section 3.1's one difference of a reason, and each of its ten other cases fails the bundle whole. Beside it: no tenant named, another tenant named, a key the pinned root set names, an act of another host, key or window, a signature line naming another host, idp assurance, a record before and after the window, a record with no readable time, and a record whose bytes are not carried."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/bundle.rs"
      - "crates/statecraft-envelope/src/host.rs"
      - "crates/statecraft-cli/src/hosted.rs"
---

# 204: A host key enrolled by an act

## 1. Purpose

Spec 127 trusts a host key only after an owner root signs its enrolment into a
root set. That needs the offline root for every host. The platform's spec 025
adds a second way: an owner of a tenant confirms an act on the desk or the
phone, and the cell records a fact its issuer signs. The key is then trusted for
that tenant's host records alone, for a bounded time.

A decision bundle proves this in the member `host_keys`. This reader ignores the
member today, so nobody can check such a key offline. This spec closes that.

## 2. Territory

This spec establishes no file. The implementing change edits
`crates/statecraft-envelope/` (the bundle reader and the judgement) and
`crates/statecraft-cli/` (the option and the report), adds the vector file under
the first crate's `tests/`, and declares its additive `extends` edges there. A
draft declares none.

## 3. Behavior

"Host record" is an artifact of the bundle's entries of type
`statecraft-cli/run-record`, `statecraft-cli/run-record-segment` or
`statecraft-cli/receipt`. "Fails whole" is a divergence: no answer is taken from
the bundle. "Erased" is as spec 203 says.

### 3.1 The text and the vector

The layout is platform spec 025 B-11 and the rules are its B-2 to B-4 and B-12,
at platform commit `865ca97ddc5731b371c3245c0985764ac758a16f`. The vector is at
that commit:

| File | SHA-256 | Cases |
|---|---|---|
| `crates/statecraft-review/tests/vectors/host-keys-bundles-v1.json` | `8cb604feb24129ba4459c9c3e7688e02aafab3d5bb621af230bddc6c34a65eb2` | 10 whole, 10 fail |

It is copied unchanged. A later platform change to it is a change to this spec.

One reason differs. For a key nothing enrols the vector says `no-root-set`,
because its reader holds no root set for hosts. `hosted decision` always has a
pinned root set, so it answers `self-anchored`, as spec 127 section 3.6 has it.
Both read `unknown`.

`host_keys` is `{ entries, facts, acts }`:

| Member | Holds |
|---|---|
| `entries` | the `platform` scope's entries, from entry one to its head when the bundle was made |
| `facts` | by identifier, each key's `host.key-enrolled` fact and every `host.key-revoked` fact |
| `acts` | by identifier, for each enrolment, the record its `act` names: the `attestation.issued` fact, the attestation, its claim and the act object. In place of an erased part, the fact of the tombstone that names it |

### 3.2 What fails the bundle whole

Under every pinned policy, with a delegated decision or without one:

- the run in `entries` does not verify by the checks `delegations.entries`
  already gets: entry one is the pinned issuer's identity, each entry follows
  the one before it, and each is signed by a key eligible in that scope then;
- a member of `facts` or `acts` is not the bytes its identifier names;
- a member of `facts` is no host-key fact, does not decode, is the payload of no
  entry of the run, or names another tenant than the others;
- `facts` holds no enrolment, or a revocation of a key whose enrolment it lacks;
- a part of an enrolment's act record is missing and no carried tombstone of the
  run names it, or is carried although one does;
- `acts` holds anything no carried enrolment names.

An act that is carried whole and does not verify fails nothing. Its key is
unknown (section 3.3).

An entry names its payload only by identifier. So the reader sees that a fact was
left out, and cannot see that it was a revocation. It does not claim to: section
3.6 says this in the report.

### 3.3 When an enrolment counts

All of these must hold:

1. The record of the act verifies under the pinned root set by the check spec 121
   section 3.6 has for an act: the issuer's two signatures, the act's exact
   bytes, a passkey's assertion, and the issuer's time.
2. The act's kind is `host.key-enrol`, and its tenant, host, public key,
   `not_before` and `not_after` are the fact's.
3. Its assurance is `passkey` or `idp`. A session confirms no enrolment.
4. The tenant is the one the caller names. The caller must name it, because a
   bundle does not state which tenant owns its repository (section 5).
5. The pinned root set does not name the key, for a host or for anything else. A
   key it names is judged by the root set alone.
6. It is the key's first enrolment in the run. A key is enrolled once, ever.

Otherwise the key reads as if no act existed. So an erased act, an erased claim
and an act with no named tenant all read `unknown`.

A revocation counts whatever can be read of its act. It only takes trust away.

### 3.4 How a record is judged

Spec 127 section 3.6's rows apply as they stand up to a verified signature. For a
key whose enrolment by act counts, these follow, and the first that applies is
the answer:

| Case | `issuerTrust` | reason |
|---|---|---|
| the signature line names another host than the enrolment | `fail` | `host-id-mismatch` |
| the artifact attestation's time is at or after that of the key's first revocation entry | `fail` | `received-after-revocation` |
| the record states no readable time | `unknown` | `evidence-time-unknown` |
| its time is at or after the earliest `since` | `fail` | `key-revoked` |
| its time is outside the window, whose ends are inside it | `fail` | `key-not-yet-effective` or `key-expired` |
| none of these | `pass` | none |

A receipt or a segment states no time of its own that this rule reads, so under
such a key it is at best `evidence-time-unknown`.

Where several lines sign one record, the answer is the best line's, in this
order: a passing signature with trust `pass`, `fail`, `unknown`; then a failing
signature; then none.

### 3.5 Evidence for a delegated decision

Spec 170 section 3.4 rule 4 accepts a record signed by a host key that a version
3 root set enrols. It also accepts one signed by a key enrolled by act, when all
of these hold, asked in this order:

1. the act's assurance is `passkey`, or the word is `enrolment-not-by-passkey`;
2. the host the signature line names is the enrolment's, and the record's own time
   is readable and inside the window, each with section 3.4's reason as the word;
3. no carried fact revokes the key, whatever its `since`, or the word is
   `key-revoked`;
4. section 3.4 answers `pass`, or the word is its reason.

Spec 170's own condition stays: the record names that same host.

Rule 3 is stricter than section 3.4 on purpose, and is the platform's. When a
record was received is the cell's word alone, and a delegated decision must not
rest on it.

The first rule that fails gives the word. So a record received after a revocation
reads `received-after-revocation` in `reason` and `key-revoked` here.

### 3.6 What `hosted decision` reports

`hosted decision` takes `--tenant <tenant>`. Its report gains `hostRecords`, one
item for each host record in the order of the scope:

| Member | Value |
|---|---|
| `attestation`, `evidenceType` | the artifact |
| `signature`, `issuerTrust`, `reason` | section 3.4's answer |
| `anchor` | `{ kind: "root-set", digest }`, `{ kind: "tenant-act", fact, assurance }`, or null |
| `forDelegate` | for a key enrolled by act, `counts` or the word of section 3.5; otherwise null |

A bundle carries the bytes of its host records only beside a delegated decision
(spec 190). Without them an item has `signature` and `issuerTrust` `unknown` and
the reason `bytes-not-carried`, or `bytes-erased` where a tombstone names them.

Where `host_keys` is carried and no `--tenant` is given, the report says that no
enrolment by act was read, and why. Where one was read, it says that a revocation
the cell left out cannot be seen. No item changes the verb's exit code.

### 3.7 What does not change

- Spec 127's root-set path, its table and its `host` verbs.
- Spec 179 section 3.2's hold: no delegated decision counts yet, so section 3.5
  decides nothing until that is lifted.
- `admission dry-run`. It fails on section 3.2's divergences and reports no host
  record.

## 4. Out of scope

- Making or sending an enrolling act. `host key request` already writes what the
  owner submits.
- The member `hostKeys` of a delegated act's own bundle (platform spec 025 B-13),
  which spec 172's gate would read.
- Reading a record's bytes from anywhere but the bundle.
- Comparing the run in `host_keys` with the run in `delegations`. The platform's
  check does not, and each is verified alone.

## 5. Resolved decisions

The three entries below are the owner's decision of 2026-12-28. Each takes the
recommendation of the draft.

**2026-12-28 (the owner): the tenant is an option the caller gives** (section
3.3 rule 4). `hosted decision` takes `--tenant`, and without it no enrolment by
act is read. A bundle does not state the tenant of its repository. Without the
option the reader could only repeat the tenant the host-key facts state, and a
key enrolled by another tenant would pass.

The alternative was that the caller gives the signed fact that registered the
repository, and the reader checks it against the repository the bundle names.
The answer would then rest on a signed statement and not on what the caller
typed. It was not chosen: the caller knows their own tenant, and no verb here
gives them that fact. A name that is not the enrolling tenant's only makes the
key read `unknown`. The alternative can be added later beside the option.

**2026-12-28 (the owner): only record bytes the bundle carries are read**
(section 3.6). An ordinary bundle then says `bytes-not-carried` for each host
record. An option that supplies the bytes can be added when somebody needs it.

**2026-12-28 (the owner): a key enrolled by a passkey act may sign evidence for
a delegated decision** (section 3.5). The cell and the platform's gate apply the
same rules, and a reader that did not would call an honest admission diverged.
Spec 179's hold on counting such a decision stays (section 3.7).

**2026-12-28: choices the implementing change made where this spec is silent.**

- The work is two changes: first the reader and its judgement in
  `crates/statecraft-envelope/`, then the option and the report in
  `crates/statecraft-cli/`, which declares its own `extends` edge.
- `hosted decision` also takes a version 3 root set in `--root-set`. It read
  version 2 only, which enrols no host, so no answer could have named a
  `root-set` anchor.
- `verify` keeps its arguments. `verify_with` also takes the tenant and, for the
  platform's vector, record bytes the caller kept. `hosted decision` gives no
  such bytes.
- Where a part of an act's record is erased and nothing carried still names it,
  one carried tombstone that serves no other part accounts for it.
- A record that no readable line signs, in a bundle with a signature line that
  cannot be read, is not called `unsigned`: that line may have signed it. It
  reads `signature` `unknown` with the reason `signature-erased`, or
  `signature-not-carried` where no such line is erased.
- A signature line that does not parse names no record, so it signs none.

## 6. Open for the owner

Nothing is open.

## Verification

```verify:cli
cargo test -p statecraft-envelope --locked --test decision_bundle host_keys
cargo test -p statecraft-cli --locked --test hosted hosted_decision
```
