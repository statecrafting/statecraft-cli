---
id: "130-ratify-verb"
title: "spec ratify records the owner's ratification of a spec.md digest at a named head, and land ratify opens the one change that flips it to approved"
status: approved
implementation: in-progress
created: "2026-12-05"
summary: >
  Amends specs 003, 006 and 063. Ratification today is a hand-written pull
  request that sets `status: approved`, adds a dated entry and regenerates
  the shards, made effective by the owner's approval of the
  `review-exception` Environment (spec 024 section 3.5). Nothing local
  records which text was ratified, and a phone has no verb to relay a
  ratification to (platform draft 010, missing surface M-7). This spec adds
  `spec ratify`, which records a ratification bound to the SHA-256 of the
  spec file's bytes at a named default-branch head and refuses when the text
  moved, and `land ratify`,
  which delivers that record as one commit, one branch and one pull request
  that change only the status line, one fixed dated entry and the derived
  shards. A desk invocation names its operator as supplied; a relayed
  invocation carries the owner's `spec.ratify` act with its issuer-signed
  record (platform draft 009), which the verb verifies against the issuer
  root the host pins. The review-exception stays the ratification
  of record until the owner decides that a profile revision accepts the
  signed act. Opening the pull request is publication, so `land ratify`
  needs its own narrowing of founding deferral F-02.
amends:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "063-land-verbs"
depends_on:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "024-review-budget-and-ratification"
  - "063-land-verbs"
  - "082-judges-and-decision"
  - "085-delivery-completes-the-spec"
extends:
  # The `ratification` record kind, its strict fold and the record in force,
  # beside the `halt` kind; the run fold skips the kind.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The fetch that reads the remote default branch's tip, the edit, entry,
  # title and body of the ratification change, and `land status`'s listing
  # of an open ratification pull request.
  - { spec: "063-land-verbs", unit: { kind: directory, path: "crates/statecraft-land/" }, nature: additive }
  # The `spec ratify` and `land ratify` verbs.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # The confined refresh of spec 085 section 3.4 step 3, asked whether the
  # producer reports the spec approved.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The `--act` file's one form, written by the host worker's relay and read
  # by `spec ratify` through the parser the relayed body is read with.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # The credential id of a passkey record, which the human-act check reports
  # for the record's `act` member.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "spec ratify binds the ratification to the SHA-256 of the bytes of specs/<spec-id>/spec.md at the commit --head names (construction file-bytes-sha256), refuses with error kind stale and reason stale-draft when --expect-digest is given and differs from it, refuses not-draft when the file's front matter status at that head is not draft, refuses head-not-on-default-branch when the head is not an ancestor of the remote default branch, and on success appends exactly one ratification record and nothing else."
    anchor: "3-2-spec-ratify"
  - id: "R-2"
    kind: requirement
    text: "The ratification record holds the spec id, the head, the sha256 of the file's bytes, the file's blob identifier, the operator as supplied, the reason, the time and the act (a verified act's id, its assurance idp or passkey, for passkey the credential id, and the digest of its record, or not-recorded); it is its own record kind in the repository's run record, which the run fold skips."
    anchor: "3-3-the-ratification-record"
  - id: "R-3"
    kind: requirement
    text: "With --act, spec ratify verifies the act's issuer-signed statecraft/human-act/v1 record by platform draft 009 section 3.10 against the platform issuer root the host pins, and never against its own clock, and refuses signature-invalid when the record does not verify, signature-unavailable when no record is carried or no issuer root is pinned, and act-mismatch when the act's kind is not spec.ratify, its decision is not approved, its subject.repository is not the RepositoryId the project maps to under cli draft 121 section 3.6 rule 7, or its subject.spec, subject.head or subject.digest (construction file-bytes-sha256) differ from the operands and the computed digest; a record that does not verify is never recorded as an unsigned act."
    anchor: "3-4-a-desk-act-and-a-relayed-act"
  - id: "R-4"
    kind: requirement
    text: "land ratify delivers only the ratification record in force for the spec, and refuses with error kind stale and reason stale-draft when the SHA-256 of the spec file's bytes at the remote default branch tip differs from the recorded sha256, and not-draft when its status there is not draft; nothing is committed or pushed on any refusal."
    anchor: "3-5-land-ratify"
  - id: "R-5"
    kind: requirement
    text: "The ratification commit's parent is the remote default branch tip, and its tree differs from the parent's only in specs/<spec-id>/spec.md, whose only changes are the status line set to approved and one fixed dated entry appended to its resolved decisions section, and in paths under the derived directory the base's producer configuration declares, regenerated by the producer the base pins under the confinement of spec 085 section 3.4 step 3; any other difference is out-of-bounds and nothing is pushed."
    anchor: "3-6-the-ratification-change"
  - id: "R-6"
    kind: requirement
    text: "land ratify pushes one branch, statecraft/ratify/<spec-id>, without force, and opens one pull request against landing.default_branch whose body holds only the fixed Statecraft-Ratification lines of section 3.7, never the operator's name or reason; it never arms, merges, approves an Environment or pushes to the default branch, and a second invocation for a delivered record answers already-delivered."
    anchor: "3-7-the-push-and-the-pull-request"
  - id: "R-7"
    kind: requirement
    text: "Both verbs refuse inside-run-attempt before any other read or write when the attempt binding is set, and no other verb of this product, loop run included, invokes either."
    anchor: "3-8-who-may-invoke-them"
  - id: "I-1"
    kind: invariant
    text: "Neither verb ratifies: the flip takes effect only when the pull request merges under spec 024 section 3.5, which this spec does not change, so until a later profile revision says otherwise the owner's review-exception approval remains the ratification of record and the local record and any signed act are evidence beside it."
    anchor: "3-9-the-transition"
  - id: "V-1"
    kind: verification
    text: "Against a fixture repository with a draft spec: spec ratify records a binding whose sha256 and blob match the file at the named head; a wrong --expect-digest, an approved spec, a head off the default branch, an act for another digest, an act for another RepositoryId, an act deciding superseded, and an act whose record does not verify under the pinned issuer root each refuse and append nothing; an act whose not_after has passed by the time of the append but whose record verifies is accepted; land ratify on an unchanged tip produces a commit whose diff against its parent is exactly the status line, the fixed entry and the derived shards, whose body carries no operator name or reason, and which spec-spine reports approved and fresh; after the tip changes the spec's bytes land ratify refuses stale-draft and pushes nothing."
    anchor: "3-6-the-ratification-change"
    inputs:
      - "crates/statecraft-land/src/deliver.rs"
      - "crates/statecraft-land/src/completion.rs"
      - "crates/statecraft-run/src/record.rs"
      - "crates/statecraft-cli/src/commands.rs"
      - "crates/statecraft-cli/src/spec_ratify.rs"
      - "crates/statecraft-host/src/relay.rs"
      - "crates/statecraft-envelope/src/human_act.rs"
  - id: "V-2"
    kind: verification
    text: "Both verbs with STATECRAFT_RUN_ID set refuse inside-run-attempt and write nothing; a re-run after a failed push resumes without a second commit; a delivered record answers already-delivered naming the pull request."
    anchor: "3-8-who-may-invoke-them"
    inputs:
      - "crates/statecraft-land/src/deliver.rs"
      - "crates/statecraft-cli/src/land.rs"
---

# 130: The ratify verbs

## 1. Purpose

Platform draft 010 (phone surface) section 3.2 relays each phone act to one
statecraft-cli verb, and its Ratify row relays `spec.ratify` to `spec ratify`
of this spec. Its section 3.7 names the gap this spec fills as M-7: "a verb that records the owner's ratification of a `spec.md`
digest and opens the change that flips `status`, and a governance profile
that accepts the signed act where cli 024 section 3.5 now requires the
GitHub review-exception". Platform draft 009 defines the signed act,
`spec.ratify`, whose subject is `{ repository: RepositoryId, spec, head,
digest: { construction: "file-bytes-sha256", value } }`, `head` being a
commit on the repository's default branch and `value` the SHA-256 of the
`spec.md` bytes there, with the decision `approved`, `superseded` or
`retired` (draft 012 B-6 `to`); its
missing surface M-6 asks the CLI to accept a recorded act for the
ratification exception. Platform draft 012 defines the
`statecraft/ratification/v1` predicate, and platform draft 013 gives
`spec.ratify` to the tenant `owner` role.

The desk has the same gap. In this repository a ratification is a pull
request written by hand, for example #463 (spec 078) and #469 (spec 080):
`status: draft` becomes `approved`, the spec gains a dated "ratification"
entry in its resolved decisions, the shards are regenerated, and the owner
approves the `review-exception` Environment on the run. Nothing records which
bytes the owner read, so a draft that changed between reading and merging is
caught only by a person noticing.

This spec covers the Specs screen's "Ratify" row and the Phone screen's
Ratify act of the owner's Control Center canvas, on the host side. It adds
two verbs, split as spec 082 splits a decision (`review land`) from its
delivery (`land open`): one records, one publishes.

## 2. Territory

No file is claimed, and no `extends` edge is declared (precedent spec 102
section 2): a draft that carried them would make the gate refuse every
change to those crates until ratification. The implementation pull request
declares them for:

- `crates/statecraft-run/` (spec 003): the `ratification` record kind and its
  fold, beside the `halt` kind of spec 050.
- `crates/statecraft-land/` (spec 063): `land ratify`, reusing the
  confined refresh and the tree bound of spec 085 section 3.4.
- `crates/statecraft-cli/` (spec 006): the `spec` group, its one verb, and
  the `land ratify` entry.
- `crates/statecraft-host/` (spec 121): the `--act` file the worker writes
  and the verb reads.
- `crates/statecraft-envelope/` (spec 005): the human-act check of spec 121,
  which reports a passkey record's credential id.

## 3. Behavior

### 3.1 The verbs

```
spec ratify <path> <spec-id> --head <commit> [--expect-digest <sha256>] [--act <file>] <operator> <reason...>
land ratify <path> <spec-id>
```

`<path>` is a registered project, as for every verb of spec 006. `spec` is a
new group, added to the help groups `crates/statecraft-cli/src/commands.rs`
lists, because no existing group names a spec; `land` already holds the verbs that act on a pull
request's way to the default branch, and `land ratify` joins them. The
operand order of `spec ratify` is `review land`'s: the subject, then
`<operator> <reason...>`.

### 3.2 `spec ratify`

It fetches the remote named `origin` and checks, in this order, refusing at
the first that fails, exit 2, appending nothing:

| Condition | Refusal |
|---|---|
| It is not inside a run attempt (section 3.8). | `inside-run-attempt` |
| `landing.default_branch` is supplied (spec 063 section 3.1). | naming the key |
| `--head` resolves to a commit. | `unknown-head` |
| That commit is the remote default branch tip or an ancestor of it. | `head-not-on-default-branch` |
| `specs/<spec-id>/spec.md` exists at that commit and its front matter `id` is `<spec-id>`. | `unknown-spec` |
| Its front matter `status` is `draft`. | `not-draft`, naming the status |
| When `--expect-digest` is given, the SHA-256 of the file's bytes at the head equals it. | error kind `stale`, reason `stale-draft`, naming both |
| When `--act` is given, the act verifies and matches (section 3.4). | that section's word |

The binding is the SHA-256 of the file's bytes, platform draft 012's
`file-bytes-sha256`, the digest platform draft 009's `spec.ratify` subject
carries. The file is read from the object database, never from a working
tree, so an uncommitted edit cannot be ratified. `--expect-digest` follows
the expected-state operands of cli draft 126 (`--expect-*`, error kind
`stale`, a `stale-*` reason), as cli draft 131's `spec return` does. It is
optional at the desk, where the verb prints the digest it bound. A relayed
invocation (platform draft 010 section 3.2, cli draft 121 section 3.6)
passes `--head` and `--act` and need not pass it, because the act's
`subject.digest` is compared with the computed digest (section 3.4); when
both are given, both must match.

### 3.3 The ratification record

On success the verb appends one record of kind `ratification` to the
repository's run record (spec 003 section 3.3), under the repository lock,
as spec 050 appends a `halt` entry. The run fold skips the kind; a
ratification fold reads it. Members:

| Member | Value |
|---|---|
| `spec` | the spec id |
| `head` | the commit `--head` resolved to |
| `sha256` | the sha256 of the file's bytes, the `specDigest` construction `file-bytes-sha256` of platform draft 012; the binding |
| `blob` | the file's Git blob identifier at that head, in the repository's object format, recorded for Git readers and not compared |
| `operator` | as supplied, and not authenticated (spec 002 section 3.35) |
| `reason` | as supplied |
| `act` | `not-recorded`, or the verified act's id, its assurance (`idp` or `passkey`, platform draft 009 B-7), for `passkey` the credential id, and the digest of the human-act record it verified |
| `at` | the time of the append |

The record in force for a spec is its latest `ratification` record. A later
`spec ratify` of the same spec replaces it, which is how the owner
re-ratifies after the text moved. The record answers `--json` through
`spec ratify`'s own output and through `land status` (section 3.7).

### 3.4 A desk act and a relayed act

**At the desk** `--act` is absent. The record says `act: not-recorded`, and
the operator is a typed name, as every operator of this product is today.
It is the owner's claim about which bytes they read, not evidence of who
they are.

**From the phone** the path is: the owner confirms a `spec.ratify` act in the
cell (platform draft 009 sections 3.1 to 3.7, platform draft 010 section
3.2); the hub relays it to the host as a `statecraft/relayed-act/v1`
delivery (platform drafts 008 and 010); the host worker of cli draft 121
section 3.6 invokes `spec ratify` with `--head` from the act's subject,
`--act` naming a file in the worker's exchange area that holds the act bytes
and its issuer-signed `statecraft/human-act/v1` record (entry, signature and
claim, platform draft 009 B-7), the act's `actor.operator` as `<operator>`,
and the reason followed by `relayed <act id> from <origin> assurance
<idp|passkey>`. Ratify is a granting act under that section's rule 4. With
`--act` the verb:

1. verifies the record by platform draft 009 section 3.10, against the
   platform issuer root the host pins and nothing else (that section's "What
   a host pins"; the host pins no per-person key): the issuer signature
   under the root (step 1), `Hash::of(act)` equal to the act id (step 2),
   and the issuer's `verified_at` within `[issued_at, not_after]` (step 4),
   and, when the record's assurance is `passkey`, the assertion under the
   credential key the record carries (step 3), requiring `assertion: pass`.
   A record at assurance `idp` (attested by the identity provider, as every
   granting act is until platform draft 009 M-1) has no assertion and is
   accepted with `assertion: idp`. It refuses `signature-invalid` when the
   record does not verify, and `signature-unavailable` when the file
   carries no record or no issuer root is pinned (cli draft 121 section 3.2
   rule 7);
2. refuses `act-mismatch` unless the act's `kind` is `spec.ratify`, its
   `decision` is `approved` (the one `to` these verbs flip to), its
   `subject.repository` is the cell `RepositoryId` the project at `<path>`
   maps to (cli draft 121 section 3.5 `repositoryId`, read from the
   project's committed `.statecraft/hosted.json` at its base, and section
   3.6 rule 7; a project with none is a mismatch), its `subject.spec` and
   `subject.head` equal the operands, and its `subject.digest.construction`
   is `file-bytes-sha256` with `subject.digest.value` equal to the digest
   the verb computed, so an act confirmed for one repository or one text
   cannot be replayed against another.

The verb never compares the act's window with its own clock (cli draft 121
section 3.6 rule 4): step 4 judges the issuer's `verified_at`, so an act
delivered after a slow heartbeat is not refused for its age.

A record that is present and fails is never recorded as `not-recorded`.
The verb verifies itself rather than trusting the worker, so a record that
names an act is one this host checked (platform draft 010 open item 4).

### 3.5 `land ratify`

It checks, in this order, refusing at the first that fails, exit 2, with
nothing committed or pushed:

| Condition | Refusal |
|---|---|
| It is not inside a run attempt. | `inside-run-attempt` |
| `landing.default_branch` is supplied. | naming the key |
| A `ratification` record is in force for the spec. | `not-ratified` |
| After a fetch, the SHA-256 of the spec file's bytes at the remote default branch tip equals the recorded `sha256`. | error kind `stale`, reason `stale-draft`, naming both |
| Its status there is `draft`. | `not-draft` |
| The base's `.statecraft/` producer configuration and pinned producer resolve, as spec 085 section 3.4 step 3 resolves them. | `producer-unresolved` |

A tip that advanced without changing the spec file's bytes is not a
refusal: the bytes the owner bound are the bytes being flipped. This is
platform draft 009's staleness rule for `spec.ratify`, judged at the host.

### 3.6 The ratification change

Then three effects, each bracketed by an intent and an outcome in a
`ratification-delivery` record, with spec 082 section 3.9's resumption:
an effect recorded done is not repeated, one left open is reconciled by
reading whether the commit, the remote head or an open pull request exists.

The commit is built as spec 085 section 3.4 builds the completion commit,
in the target's Git directory and in no workspace:

1. **Export.** The tip's tree is exported to a scratch directory in the
   delivery exchange area of the product home.
2. **The edit.** In `specs/<spec-id>/spec.md`, inside the front matter, the
   one line that begins `status:` becomes `status: approved`; none or more
   than one is `spec-not-draft`. Then one entry is appended as the last
   paragraph of the one level-two section whose heading ends `Resolved
   decisions` or `Decisions`; none or more than one is `no-decisions-section`.
   The entry is fixed text, with only the date (the record's `at`, UTC), the
   sha256, the head and the record's digest substituted:

   > **<date>: ratification.** This change flips the spec from `draft` to
   > `approved` for the text with sha256 `<sha256>` at `<head>` (ratification
   > record `<digest>`). The flip takes effect only through the owner's
   > approval of the `review-exception` Environment on this pull request's
   > run, which the gate enforces and which is the ratification of record.
   > This entry records that mechanism; it is not itself evidence of the
   > approval.

   No operator name, no reason, and no other line is touched; the
   `implementation` line stays as it is.
3. **The refresh.** The base's pinned producer runs `compile` and `index`
   over the scratch tree inside the protected evidence boundary, exactly as
   spec 085 section 3.4 step 3 runs it, and must then report the spec
   `approved` and the tree fresh; otherwise `refresh-failed`, exit 4. A
   producer that could not be resolved never reaches this step: section 3.5
   refuses it as `producer-unresolved`, exit 2.
4. **The bound.** The scratch tree is read as data and compared with the
   tip's. Only the spec file, whose bytes must be exactly step 2's edit of
   the bytes whose SHA-256 is the recorded `sha256`, and paths under the declared derived directory may
   differ; any other path is `out-of-bounds`, exit 2, naming the first.

The commit's parent is the tip. Its author and committer are the operator's
Git identity; it is signed when `governance.require_signed_commits` is set,
and a signature that cannot be made is `unsigned`, exit 2. Its message is
`spec(<NNN>): ratification by the owner's review-exception approval`, the
form this repository's ratification pull requests use, where `<NNN>` is the
spec id's number.

### 3.7 The push and the pull request

The branch `statecraft/ratify/<spec-id>` and nothing else is pushed to
`origin`, without force; a remote branch of that name at another head is
`branch-exists`, exit 2. The pull request is opened through the operator's
`gh` against `landing.default_branch`, not as a draft, titled as the commit
message, with a body of fixed lines only (spec 082 section 3.10's rule:
every value an identifier, a digest or a closed word):

```
Statecraft-Ratification: <spec-id> sha256 <sha256> blob <blob> head <head>
Statecraft-Ratification-Record: <record digest>
Statecraft-Ratification-Act: <act id> assurance <idp|passkey> | not-recorded
```

The operator's name and reason are not in the body: the body is read by
other gates and a typed string must never become one of their lines. `land
ratify` stops there. It does not arm, wait, merge or approve an Environment;
the required checks, the hosted review, the review-exception and the merge
queue judge the pull request as any other. A delivered record answers
`already-delivered`, exit 0, naming the pull request. `land status` lists an
open ratification pull request with its spec id and record digest.

A failed push or `gh` call is exit 4, recorded as that effect's outcome.

### 3.8 Who may invoke them

Both verbs read the environment before any other read or write and refuse
`inside-run-attempt`, exit 2, when `STATECRAFT_RUN_ID` or
`STATECRAFT_ATTEMPT` is set (spec 063 section 3.9, which now names seven
verbs). `loop run` never invokes either: spec 083's step set is closed and
does not gain them, and the 2026-12-03 reading of `F-02` for `loop run`
covers `land open` and `land arm` only.

The check is not a security boundary (constitution VIII). A person, or an
agent at the desk outside a run attempt, can type any operator name. That is
why section 3.9 holds: neither verb can make a spec approved on `main`.

### 3.9 The transition

Spec 024 section 3.5 is unchanged. A pull request that moves a spec to
`approved` needs the owner exception, and the `review-exception` approval on
that run is the ratification of record, as the owner endorsed on 2026-10-20
while calling the GitHub levers transitional. The local record, and for a
relayed act the `spec.ratify` act and its issuer-signed record in the
cell, are evidence beside it: they say which bytes were ratified and, for a
relayed act, that the owner confirmed exactly those bytes at the recorded
assurance: attested by the identity provider (`idp`) until platform draft
009 M-1, by the owner's passkey (`passkey`) after it.

A later setup profile revision may accept the signed act in place of the
Environment approval. That is a change to the gate, reserved to the owner,
and is not made here. What it would need is listed in section 3.11 (G-3).
Until it lands, a phone ratification ends with an open pull request waiting
for the owner's exception, which the owner can approve from GitHub on the
same phone.

### 3.10 Surfaces that exist today

| Surface | Where |
|---|---|
| Ratification as a merge condition, detected from the two trees, needing the owner exception | spec 024 section 3.5 |
| One commit, one branch, one pull request from an operator's process, with resumption | spec 082 section 3.9, `crates/statecraft-land/src/deliver.rs` |
| The confined producer refresh and the tree bound | spec 085 section 3.4, `crates/statecraft-land/src/completion.rs` |
| A non-run record kind in the run record, skipped by the run fold | spec 050 section 3.1, `crates/statecraft-run/src/halt.rs` |
| The attempt-binding refusal | spec 063 section 3.9 |
| Verb parsing and help groups | `crates/statecraft-cli/src/commands.rs` |

### 3.11 Surfaces that do not exist

| # | Missing surface | Owner |
|---|---|---|
| G-1 | The `spec.ratify` act, its confirmation and its record in the cell | platform draft 009; the `owner` role, platform draft 013 |
| G-2 | `ratify` in the host worker's closed set of relayed acts, as a granting act, with the issuer root it verifies against | cli draft 121 section 3.6, which carries the row (`spec.ratify` to `spec ratify`) and rule 4; the pinned root's source is its section 3.2 rule 7, a public pin file named at `host login` |
| G-3 | A profile revision whose `ci-gate.sh` accepts, for a ratification, a verified `statecraft/ratification/v1` attestation naming a human act over exactly the pre-flip digest, in place of the Environment approval; it needs a way for CI to verify the act offline (a committed decision bundle under platform 009 section 3.10, or a read from the cell) | a later statecraft-cli spec amending 024 and 002's setup profile, after the owner decides |
| G-4 | Submitting a desk ratification to the cell as `statecraft/ratification/v1` with `act: not-recorded`; platform draft 012 B-6 requires `actor: PrincipalRef`, which a desk operator who is not authenticated lacks | none: not to be built, by the owner's decision of 2026-12-06 (section 5); a desk ratification stays on the host, and a cell `statecraft/ratification/v1` record comes only from a relayed act (platform draft 009, draft 012 B-6) |
| G-5 | A register line for a repository whose practice records ratification outside the spec (the platform's adoption register) | a later revision of this spec, see section 5 |

## 4. Out of scope

- Ratifying by any path that bypasses spec 024 section 3.5, or making the
  local record or a signed act sufficient on its own (section 3.9).
- `superseded` and `retired`: platform draft 012's predicate admits them;
  these verbs flip `draft` to `approved` only.
- Ratifying several specs in one change, or a spec together with code.
- Restacking or closing a ratification pull request whose base moved; the
  owner closes it and re-ratifies.
- Editing any prose other than the status line and the one entry, such as a
  verification note that says "pending ratification".
- The phone's card, the cell's confirmation and the hub relay (platform
  drafts 008, 009, 010).

## 5. Resolved decisions

**2026-12-05: two verbs, not one.** Spec 082 separates the decision from its
delivery, and `F-02` is narrowed per verb. `spec ratify` publishes nothing
and needs no narrowing; only `land ratify` does. A host that cannot publish
can still record a relayed ratification.

**2026-12-05: bind the Git blob and the file's sha256.** Platform draft 009's
subject names the blob at a head; platform draft 012's claim names
`file-bytes-sha256`. The record carried both, so either reader could check
it. (Superseded by the 2026-12-06 entry on the digest binding: the digest
alone binds; the blob is recorded for Git readers and never compared.)

**2026-12-05: the head must be on the default branch.** Ratification is of
text the corpus holds, not of a branch's proposal; a draft still in review
is ratified after its draft pull request merges, as #461 and #463 did.

**2026-12-05: the entry is fixed text without names.** The text of the
existing ratification entries (spec 078's of 2026-12-02) is kept, with the
binding added. A typed operator name or reason never reaches a file the
gates parse.

**2026-12-05: the decision entry only, first.** This repository records a
ratification in the spec itself. The platform repository records it in its
adoption register, in free prose that no fixed line reproduces. A declared
register form waits for a second repository that wants one (G-5).

**2026-12-05: the verb verifies a relayed act itself.** Trusting the worker
would make the record's `act` member a claim of another process; platform
draft 010 open item 4 recommends host-side verification from the first
slice.

**2026-12-06: the binding is the file-bytes digest, guarded by
`--expect-digest`.** Platform draft 009 now binds `spec.ratify` to `{
repository: RepositoryId, spec, head, digest: { construction:
"file-bytes-sha256", value } }` with no blob and no pull request, and judges
it stale when the bytes at the default branch's current head no longer have
that digest. The verb, the record and `land ratify` bind the same digest,
the act's decision is compared as `approved` (draft 012's `to`), and the
blob stays in the record for Git readers only. The guard follows cli draft
126's convention, `--expect-digest` refused as error kind `stale` with
reason `stale-draft`, the same words cli draft 131's `spec return` uses;
`--blob` and `text-moved` are gone. A relayed call passes `--head` and
`--act` (platform draft 010 section 3.2, cli draft 121 section 3.6), and
the act's digest is the guard.

**2026-12-06: a relayed act is verified under the pinned issuer root, not a
per-person key, and not against the host's clock.** Platform draft 009
section 3.10 ("What a host pins") and cli draft 121 section 3.6 rule 4 have
the host pin only the platform issuer root and verify the issuer-signed
human-act record, with the issuer's `verified_at` inside the act's window.
The verb applies that procedure, so `act-expired` and the pinned key set are
removed. Granting acts are `assurance: idp` until platform draft 009 M-1
(deferred by the owner on 2026-12-05) and `passkey` after; the record keeps
which, and a credential id only for `passkey`, so nothing here claims a
passkey consent the record does not carry. Cites of cli draft 121's rule 3
for granting acts now name rule 4, which is the granting rule there.

**2026-12-06: the repository is the cell `RepositoryId`.** An act names its
repository by `RepositoryId` (platform draft 009); cli draft 121 section
3.6 rule 7 maps it to a project through the `repositoryId` its section 3.5
reads from the project's committed `.statecraft/hosted.json`. The verb
compares the act's `subject.repository` with that id instead of the
`origin` remote's `<owner>/<name>`.

**2026-12-06 (owner's decision): a desk ratification stays on the host.**
Former section 6 item 5, option (a). Platform draft 012 B-6's
`statecraft/ratification/v1` requires `actor: PrincipalRef`, which a desk
operator who is not authenticated does not have. A ratification recorded
at the desk is therefore recorded on the host only, and a cell
`statecraft/ratification/v1` record requires a relayed act, whose actor
the cell already knows. Submitting the desk record with an actor taken
from the host's hub login (option (b)) would attribute a typed name's claim
to whichever person enrolled the host, so it is not taken, and G-4 has no
owner. Neither verb here submits anything to the cell, so sections 3.1 to
3.10 are unchanged.

**2026-12-09 (owner's decision): `F-02` is narrowed for `land ratify`.**
Former section 6 item 1. Option (a), as recommended, decided at this spec's
ratification. The founding record's section 5 and spec 001 section 5 carry the
entry of 2026-12-09: only the bounded ratification change, one branch, one
pull request, never inside a run attempt, never by `loop run`, never arming,
merging or approving an Environment, and recorded. The verb cannot make a spec
approved; the exception still can.

**2026-12-09 (owner's decision): a relayed act may invoke `land ratify`.**
Former section 6 item 2. The owner took the recommendation: only for a record
whose act verified, as a granting act under cli draft 121 section 3.6 rule 4. A
desk-only `land ratify` would leave every phone ratification waiting for a
person at the desk before the exception can even be asked for.

**2026-12-09 (owner's decision): a signed act does not yet replace the
review-exception (G-3).** Former section 6 item 3. The owner took the
recommendation: not yet. It is revisited when platform draft 009 is built with
its M-1, platform draft 013's `owner` exists, and CI can verify the act
offline; then a profile revision accepts either the exception or the verified
act, and the exception is retired by a separate decision.

**2026-12-09 (owner's decision): any named operator may run `spec ratify` at
the desk.** Former section 6 item 4. The owner took the recommendation: the
unauthenticated operator name is accepted for now, because section 3.9 keeps
the exception as the authority. It is revisited when cli draft 121's hub login
gives the host an authenticated person.

**2026-12-10: choices of the implementation.** The design was silent on
each; none changes a requirement. `landing.default_branch` is read from the
declaration committed at HEAD, as spec 063's verbs read it, and its refusal
word is `land open`'s `landing-unsupplied`. `--head` takes anything Git
resolves to a commit except a word beginning with `-`, and the record holds
the commit id. A spec id that is not one path component of letters, digits,
`-`, `_` and `.` is `unknown-spec`. `--expect-digest` and `sha256` are 64
lowercase hexadecimal digits. The record's `act` member is the string
`not-recorded` or a map `{ id, assurance, credential, record }`. The record
digest is the SHA-256 of the record's payload as stored, as spec 082's
record digests are. A fetch that fails, a held repository lock and a
ratification record that does not read are the product's ordinary failure
(exit 4), lock refusal (exit 2) and failure (exit 4); none appends. The
implementation lands in parts: the record and the desk `spec ratify` first,
then `land ratify`, then `--act`, which the verb takes as usage until then.
For `land ratify`: `already-delivered` is answered before any remote read. A
commit recorded done is reused only while its parent is still the tip; on a
moved tip a new one is made. `spec-not-draft`, `no-decisions-section` and
`land open`'s `origin-not-github` are exit 2, decided before the first
effect. The entry follows the section's last line that is not blank, a
heading inside fenced code is no heading, and `<NNN>` is the digits the id
begins with. The scratch tree lies under `ratify/<spec-id>` of the
repository's exchange area. `land status` reads the spec id from the branch
name and the record digest from the body's record line, as a `ratification`
member of the pull request's row.

**2026-12-10 (owner's decisions): `--act` is built with spec 121.** The
build stopped at R-3 because three things it needs are not on `main`: the
issuer root pin has no writer before spec 121's `host login --issuer-root`,
the `--act` file has no byte form, and the repository holds no passkey
assertion verifier. The owner decided:

- R-3 waits for spec 121, which defines the pin and the worker that writes
  the file. No file form is fixed before then, `--act` stays a usage error,
  and this spec stays `in-progress`.
- The passkey assertion verifier comes from a new dependency of this
  repository, not from a platform crate. Under spec 044 a new direct
  dependency is its own change.
- `producer-unresolved` (section 3.5) is answered when the base's pinned
  producer program, or the export of the base, does not resolve.

**2026-12-19 (implementation): the `--act` file and the act member.**
Spec 121's pin, worker and human-act check are on `main`, so `--act` is
built. The file is one JSON object `{ act, actId, record }`, the act bytes
and the human-act record (`attestation`, `entry`, `objects`) exactly as
spec 121's relayed body carries them, base64url without padding; the
worker writes it owner-only under its host directory's `acts/`, and the
verb reads it with the parser the relayed body is read with, then checks
the record again under the host directory's `issuer-root.json`. A file of
another form, or larger than 4 MiB, is `signature-invalid`; one without
`record` is `signature-unavailable`, as is a record at `session`
assurance, and a file that cannot be read is the ordinary failure, exit 4.
The act's `subject.head` is compared with the commit `--head` resolved to.
The `RepositoryId` is the `repository` of `.statecraft/hosted.json` as
committed at HEAD, when that declaration names the act's `cell`; with no
such declaration the act is `act-mismatch`. The record's `act.record` is
the human-act attestation's id, and `act.credential`, for `passkey`, is
the credential id in lowercase hexadecimal.

## 6. Open for the owner

1. **F-02 for `land ratify`.** Closed by the owner on 2026-12-09 (section 5):
   option (a), `F-02` is narrowed for `land ratify` on the conditions of
   sections 3.5 to 3.8. Kept as a numbered entry so later references stay
   stable.
2. **May a relayed act invoke `land ratify`?** Closed by the owner on
   2026-12-09 (section 5): a relayed act may invoke `land ratify`, only for a
   record whose act verified. Kept as a numbered entry so later references
   stay stable.
3. **Does a signed act replace the review-exception (G-3)?** Closed by the
   owner on 2026-12-09 (section 5): a signed act does not yet replace the
   review-exception. Kept as a numbered entry so later references stay stable.
4. **Who may run `spec ratify` at the desk.** Closed by the owner on
   2026-12-09 (section 5): any named operator may run `spec ratify` at the
   desk for now. Kept as a numbered entry so later references stay stable.
5. **How a desk ratification reaches the cell (G-4).** Closed by the owner
   on 2026-12-06 (section 5): option (a), host-only. Kept as a numbered
   entry so later references stay stable.

## Verification

Each line is one command. The first is the record and its folds (R-2). The
second is the desk `spec ratify` through the built binary: the binding and
each refusal of section 3.2, and `inside-run-attempt` (the desk half of V-1
and V-2). The third is the ratification change's edit, entry, title and
body. The fourth is `land ratify` through the built binary: the change on an
unchanged tip, each refusal of sections 3.5 to 3.7, the resumes and
`already-delivered` (R-4 to R-7, the delivery half of V-1 and V-2). The
fifth is `land status`'s listing. The sixth is `spec ratify --act` through
the built binary: an act that verifies under the pinned issuer root, and
each refusal of section 3.4 (R-3, the act cases of V-1); the seventh is the
act file's one form, shared by the worker and the verb.

```verify:cli
cargo test -p statecraft-run --locked --test ratification
cargo test -p statecraft-cli --locked --test spec_ratify
cargo test -p statecraft-land --locked --lib ratify
cargo test -p statecraft-cli --locked --test land_ratify
cargo test -p statecraft-cli --locked --test land status_lists_an_open_ratification_pull_request
cargo test -p statecraft-cli --locked --test spec_ratify_act
cargo test -p statecraft-host --locked --test relay act_file
```
