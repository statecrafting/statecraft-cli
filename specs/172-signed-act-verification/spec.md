---
id: "172-signed-act-verification"
title: "Setup profile revision 50 verifies the owner's act from the cell by its raw passkey assertion against owner credentials pinned at the base, and a delegated act by its chain, as platform spec 021 B-6, B-7 and B-9 say"
status: approved
implementation: in-progress
created: "2026-12-19"
summary: >
  Amends spec 169, and through it specs 119 and 133, spec 002 for one setup
  parameter and spec 006 for one verb. Platform spec 010 M-7 asks for a
  statecraft-cli profile revision whose gate verifies every act it consumes
  as platform 021 says: an owner act by its raw passkey assertion against
  owner keys pinned outside the cell (B-6), a delegated act by the chain from
  those keys (B-7), and a loosening policy link by its disclosure digest
  (B-9). Spec 169's gate verifies only an SSH signature over its own
  statement. This spec adds the cell's act record beside it, typed per
  reason, verified by a pinned statecraft-cli release, carried by 169's
  approval App, and built into the same revision 50. The delegated path is
  off unless declared.
amends:
  - "169-github-app-identities"
  - "002-environment-lifecycle"
  - "006-command-surface"
  - "119-signed-owner-exception"
  - "133-mechanical-completion-rule"
depends_on:
  - "002-environment-lifecycle"
  - "006-command-surface"
  - "024-review-budget-and-ratification"
  - "119-signed-owner-exception"
  - "127-host-signing-key"
  - "130-ratify-verb"
  - "133-mechanical-completion-rule"
  - "141-owner-signers-required"
  - "169-github-app-identities"
  - "170-admission-policy-v3"
extends:
  # The parameter of section 3.3. Its dependency line comes first, by itself:
  # "crates/statecraft-home/Cargo.toml" takes the envelope crate by path, and
  # "Cargo.lock" gains that edge and no package.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The verb of section 3.7.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # The pinned credentials and the check of an owner act under them.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  # The passkey fixture its suite and the verb's share.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "The optional setup parameter governance.cell_acts is exactly an object with the members cell, an https origin with no path and no default port; repository, the platform RepositoryId the project maps to; verifier, an exact statecraft-cli release version; credentials, one to sixteen entries each exactly owner, a rauthy subject, id, a base64url credential id, alg, one of -7, -8, -37 and -257, and key, the base64url COSE public key, with every owner named by at least two entries and no id repeated; optionally root_set, sha256: and 64 lowercase hex, the digest of the version 3 root set that holds the platform issuer's root and enrols host keys; and optionally delegated, exactly true, declared only with root_set; anything else refuses the plan; it is rendered into the policy as parameters.cellActs and is absent when not declared."
    anchor: "3-3-the-pinned-owner-credentials"
  - id: "R-2"
    kind: requirement
    text: "Where ci-gate requires the owner's act, it also admits a statecraft/human-act/v1 record of platform 009 found where spec 169 section 3.4 finds a version 2 record, only when its assurance is passkey, the act bytes hash to its subject, the act's cell equals the pinned cell, the assertion passes platform 009 section 3.5 steps 1 to 4 (client data, relying-party hash, UP and UV both set, signature) under the pinned credential whose id the assertion names, and the act's kind, decision and subject equal what section 3.5 computes for that reason."
    anchor: "3-4-an-owner-act-from-the-cell"
  - id: "I-1"
    kind: invariant
    text: "ci-gate never takes a credential key, cell origin, RepositoryId, root set or verifier from the record or the candidate, never admits a record whose carried credential key differs from the pinned one, never admits on an idp or session assurance, on the issuer's signature alone, on a check run's conclusion or on which App or person posted, and never admits a delegated act of kind repository.authority."
    anchor: "3-4-an-owner-act-from-the-cell"
  - id: "R-3"
    kind: requirement
    text: "Each reason ci-gate requires the owner for needs its own cell act: a ratification a spec.ratify deciding approved whose subject.digest is the SHA-256 of the spec.md bytes at the merge base, with the head's file differing from them only as spec 130 R-5 allows; a move to complete a spec.complete whose subject.digest is the SHA-256 of the spec.md bytes at the head; an authority change a repository.authority whose subject.tree is the head's git tree oid with its format; unanswered findings a review.exception whose subject.tree is the head's git tree oid with its format and whose subject.verdict and subject.findings match the review record ci-gate reads for the head, or, on a head whose tree differs, whose subject.content equals the base branch and the spec 169 section 3.3 digest ci-gate computes for the head and whose subject.findings is the SHA-256 of that head's verdict's findings member; each with subject.repository the pinned RepositoryId; a skipped release-candidate review has no cell act; one version 1 or version 2 signature still admits every reason, as specs 133 and 169 say."
    anchor: "3-5-which-act-each-reason-needs"
  - id: "R-4"
    kind: requirement
    text: "A delegate act admits nothing unless governance.cell_acts declares delegated; then ci-gate admits a delegated spec.ratify, spec.complete or review.exception only after verifying from the pinned credentials each condition of section 3.6: the policy chain's assertions back to the first link, a strict link with no overrides excepted; each loosening link's disclosure digest against the platform 021 section 3.10 record rebuilt from its two links and the overrides in force; the latest link naming delegate for the act's kind and repository; the grant's assertion, scope, expiry at the act's time and absence from the revocations carried; the delegate's signature over the act bytes by the key the grant names; the issuer's signature on the record under the root set the base pins; a chain of depth one rooted in a pinned owner; the act no more than 24 hours newer than the carried chain checkpoint; and, for spec.complete and review.exception, spec 170 section 3.4's evidence bound to the head's tree under the root set whose digest the base pins; a delegated review.exception binds the head's git tree oid only, with no carry-over; any condition that fails or cannot be read admits nothing."
    anchor: "3-6-a-delegated-act"
  - id: "R-5"
    kind: requirement
    text: "statecraft-cli act verify <record> --policy <policy> --reason <reason> with the operands section 3.5 names answers admitted with exit 0, or not admitted with exit 1 naming the first failing check, refuses with exit 2 a policy that declares no cellActs, and with --json answers one object; it reads no repository, network, clock or state of its own; ci-gate runs it only at the release the base pins, after gh attestation verify accepts that release's build provenance, and an absent, unverified or failing verifier admits no cell act."
    anchor: "3-7-the-verifier-verb"
  - id: "R-6"
    kind: requirement
    text: "A project that declares no governance.cell_acts renders and is gated at revision 50 exactly as spec 169 alone renders and gates it; one that declares it gains in statecraft-ci.yml only the verifier's install and provenance step, and ci-gate.sh is the only other template that changes."
    anchor: "3-10-the-revision"
  - id: "V-1"
    kind: verification
    text: "With throwaway credentials and an issuer made in the test, the rendered gate admits a passkey record for each reason with the subject section 3.5 computes, and an owner review.exception on a rebased head whose content digest and findings are unchanged, and refuses that act when either changed, a repository.authority or delegated act on a moved tree, a delegated act without the issuer's signature, an idp or session record, an unpinned credential, a record carrying another key for a pinned id, UV clear, another cell origin, another RepositoryId, the wrong kind for the reason, a ratification whose head file differs beyond spec 130's shape, one act for a change with two reasons, and an unverified verifier; without delegated it refuses every delegate act, and with it refuses each failing condition of section 3.6 in turn and any repository.authority; a plan refuses a credential list naming an owner once; a project without cell_acts renders as spec 169 alone."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
      - "crates/statecraft-cli/src/commands.rs"
      - "specs/169-github-app-identities/spec.md"
---

# 172: Revision 50 verifies signed acts as platform 021 says

## 1. Purpose

Platform spec 010 item M-7 asks for a statecraft-cli setup profile revision
whose gate verifies every act it consumes as platform spec 021 says: an
`owner` act by its raw passkey assertion against owner keys pinned outside
the cell (B-6), a `delegate` act by the chain from those keys, the
delegate's signature and B-4's evidence (B-7), and a loosening policy change
by its disclosure digest (B-9). No statecraft-cli spec names that revision.

Spec 169 (revision 50) is the nearest: its gate verifies an SSH signature
over its own five-line statement, carried by an approval App, and it admits
no delegated act (169 section 3.4 rule 4). This spec adds what M-7 needs to
the same revision, and says where the two texts disagree.

## 2. Territory

This spec establishes no file. The implementing change is spec 169's: it
edits `ci-gate.sh` and `statecraft-ci.yml` under the profile and the
parameters in `crates/statecraft-home/src/setup.rs` and `setup_input.rs`,
under the additive `extends` edge on `crates/statecraft-home/` that 169's
change declares, and adds the `act verify` verb (section 3.7) in
`crates/statecraft-cli/`, under an additive `extends` edge on the spec that
establishes it. A draft declares none. The act records, the policy chain,
the disclosure text and the approval App are the platform's (section 3.9).

## 3. Behavior

### 3.1 Which text decides

1. **Platform 021 decides what a valid act from the cell is**: its kind and
   subject (021 B-5, platform 009 section 3.2), the assertion and the key it
   verifies under (B-6), the delegated chain (B-7) and the disclosure (B-9).
2. **Spec 169 decides the courier and the check names**: the approval App,
   the `statecraft-owner-act` check run, where a record is looked for and
   how many (169 sections 3.2 and 3.4 rule 1), and the re-post on an
   unchanged digest.
3. **Spec 169 also decides the desk path**: the version 1 and version 2 SSH
   statements under `governance.owner_signers` (specs 119 and 141). This
   adjusts the split the request proposed. 021 B-6 says the gate accepts
   an owner act "only after verifying the act record and its raw passkey
   assertion", but 021 is about acts the cell records, and its threat is a
   compromised cell. An SSH signature made at the desk by a key the base
   pins never passes through the cell, so B-6's purpose holds for it, and
   the owner kept it on 2026-12-19 (169 section 6 item 4). Reading B-6 as
   retiring it would undo an owner decision by inference. The platform
   confirmed this reading on 2026-12-19 (section 5); section 6 item 1
   leaves it to the owner's ratification.

### 3.2 The conflicts, and how each is settled

| # | Spec 169 | Platform 021 (with 009 and 010) | Settled |
|---|---|---|---|
| 1 | The owner's act is an SSHSIG under namespace `statecraft-reserved-act` over a text statement (169 R-2) | An owner act is a `statecraft/human-act/v1` record whose raw WebAuthn assertion signs the BLAKE3 challenge of canonical DAG-CBOR act bytes (021 B-6; 009 B-1, B-7) | Both admit: the record by section 3.4, the SSH statement as 169 says (section 3.1 rule 3; item 1) |
| 2 | Keys are SSH public keys in `governance.owner_signers` | Keys are owner credential keys "in the repository's governance profile, where `owner_signers` lives today", at least two authenticators per owner (021 O-8) | A sibling parameter in the same block, two per owner enforced (section 3.3; item 8) |
| 3 | A security-key signer is admitted with user presence alone unless marked `verify-required` (spec 141, kept by 169) | UP and UV both set (009 B-5 step 3) | UP and UV for a cell act; the SSH path keeps 141 (section 3.4) |
| 4 | The statement is untyped: one signature admits every reason a change carries (169 R-3; spec 133 R-4) | Every act is typed and content-bound (021 B-5) | One cell act per reason (section 3.5); one SSH signature still admits all (item 3) |
| 5 | The act binds a content digest that survives a rebase (169 section 3.3) | `review.exception` and `repository.authority` bound "the change's tree digest", which neither 021 nor 009 constructed | The platform's answer (statecrafting/statecraft PRs #243 and #244): the git tree oid with its format; an owner `review.exception` also carries 169's digest and the findings digest and is admitted across a rebase when both are unchanged; `repository.authority` and every delegate act bind the tree only (section 3.5; item 2) |
| 6 | The statement names `<owner>/<name>` | Subjects name a platform `RepositoryId` (009 section 3.2) | The base pins the `RepositoryId` (section 3.3) |
| 7 | (no ratification form) | `spec.ratify` binds the `spec.md` bytes only, not the pull request's other changes (009; spec 130) | Admitted only for spec 130 R-5's commit shape (section 3.5) |
| 8 | Only a pinned signer's own signature admits; a delegation chain admits nothing "until a later spec amends this" (169 section 3.4 rule 4, item 8) | The gate accepts a delegate act after verifying its chain (021 B-7; 010 M-7) | This is that spec: specified, off unless declared (section 3.6; item 5) |
| 9 | (no disclosure) | The gate rebuilds the disclosure from two policy links and checks its digest (021 B-9, section 3.10) | Required, in the record form of 021 section 3.10 at platform main cad770eb (section 3.6.1), checked against the shared vector (section 3.9 Q-2) |
| 10 | The record is the v2 statement, signature and ledger digest (169 section 7 P-2) | The record is 009's attestation, and a delegate act needs its chain, grant, revocations and evidence (021 B-7) | One armored bundle in 169's carriers (section 3.8) |
| 11 | ci-gate verifies with `ssh-keygen`, no new CI dependency (169 section 6 item 9) | BLAKE3, DAG-CBOR and COSE are needed, which no runner tool computes | A pinned, attested statecraft-cli verifier for cell acts only (section 3.7; item 4) |
| 12 | The record is checked by its signature only | B-6 verifies the owner's assertion against a pinned key; B-7 checks the issuer's signature too, though it proves nothing by itself; a `recorded` act is verified by the issuer's signature and the chain only (021 section 3.7); B-4's evidence needs a host's enrolled key or, for a cell record, the issuer | By who acts: an owner act by the pinned credential alone; a delegate act also by the issuer's signature under the pinned root set; evidence as B-4 (sections 3.4, 3.6; item 6) |

An owner `review.exception` survives a rebase only while the review's
findings are byte-identical: no finding has an identity that survives a
re-run, so the whole findings member is bound, and a new, changed or
reworded finding needs a new act (PR #244).

### 3.3 The pinned owner credentials

`governance.cell_acts` (R-1) sits beside `governance.owner_signers`, which
021 O-8 names as the place. Its `credentials` are the owners' passkeys as
rauthy registered them (009 section 3.5 step 4's algorithms), copied by the
owner, never fetched by the gate. `cell` is the origin an act's `cell`
member must equal, and its host is the relying party (009 section 3.5
step 2). `repository` is the `RepositoryId` the project maps to (spec 121 section
3.6 rule 7, as spec 130 reads it).
Every owner is named by at least two credentials (021 O-8: for example a
phone passkey and a hardware key). `root_set` pins, by digest, the version
3 root set (spec 127) that holds the platform issuer's root and enrols host
keys, the set spec 170 reads; the bundle carries the set and the gate
admits it only when its digest equals the pinned one. It is needed for a
delegate act and a `recorded` act, never for an owner act (item 6).

Adding or rotating a credential edits the policy, which is in the base
policy's authority set, so the change needs the owner's act under the keys
the base pins: 021's floor kind `repository.authority` signed by an
existing credential, or a version 1 or 2 SSH signature. Neither key set
ever comes from the candidate.

### 3.4 An owner act from the cell

R-2 is platform 009 section 3.10 steps 2 and 3 run by the gate, with one
change that is B-6: the credential key is the pinned one, never the
`credential.cose_key` the record carries, and a record whose carried key
differs from the pinned key for that id admits nothing (I-1). So
009's `binding: cell-attested` becomes a binding the base pins. An `idp`
assurance is refused because B-6 asks for a raw passkey assertion, and a
`session` one because every act ci-gate consumes is granting. The issuer's
signature is not checked for an owner act: the pinned credential decides
(B-6; item 6). The act's `not_after` is not compared
with the gate's clock, as spec 130 does not.

The SSH path is unchanged: version 1 and version 2 statements verify as
specs 119, 141 and 169 say, a security-key signer with UP alone unless
marked `verify-required`.

### 3.5 Which act each reason needs

ci-gate already computes each reason from the two trees (specs 024, 119,
133, 134). For each it builds the expected act and passes it to the
verifier (R-3):

| Reason | Kind and decision | Subject ci-gate computes |
|---|---|---|
| ratification (024 section 3.5) | `spec.ratify`, `approved` | `spec` the id; `digest` `file-bytes-sha256` of `spec.md` at the merge base; `head` an ancestor of the base branch; the head's file differs from those bytes only by spec 130 R-5's status line and fixed entry |
| move to complete (133, 134) | `spec.complete`, `complete` | `spec` the id; `digest` SHA-256 of `spec.md` at the head; `verification` carried, not recomputed (section 3.9 Q-3) |
| authority change (119) | `repository.authority`, `accept` | `tree` the head's git tree oid with its format; which authority paths changed is not in the subject: ci-gate computes it by diffing that tree against the base over the authority set the base's policy defines |
| unanswered findings (119) | `review.exception`, `accept` | `tree` the head's git tree oid with its format; `content` the base branch and spec 169 section 3.3's digest for the head; `verdict` SHA-256, as 64 lowercase hex, of the exact bytes of the review verdict record ci-gate reads for the head: the evidence record the review job uploaded, which the `statecraft-ai-review` check run on that head carries byte for byte (spec 062 R-1), the verdict accepted; `findings` SHA-256 of that record's findings member, its bytes as the record carries them |

**What a change's act binds** is the platform's answer to Q-1 (platform
009 section 3.2 and 021 section 3.5 on statecrafting/statecraft main: the
subject definitions at 4e345dd, PR #243, and the owner-held carry-over at
75353eb8, PR #244):

1. The `tree` of `review.exception` and `repository.authority` is the git
   tree oid of the revision, as its `revision.registered` `tree` (platform
   spec 005), format included, the value 021 B-4 binds a delegate's
   evidence to; `.statecraft/derived/` is inside it. It is not spec 169's
   content digest.
2. `repository.authority`, whoever takes it, and every delegated act bind
   that tree only: a rebase that changes the tree needs a new act.
3. An owner's `review.exception` also carries `content` and `findings`.
   On a head whose tree differs from the act's `tree`, ci-gate admits it
   when the digest it computes itself for that head and base equals
   `content` and the head's review record's findings member digests to
   `findings`; otherwise a new act is needed. 169's digest is cited as it
   stands at statecraft-cli `36a3d525`, its ratification, and this spec
   does not change it.
4. A carried owner act does not cover, and the confirming card discloses:
   files under spec 169 section 3.3.1's derived prefixes, which are not in
   the digest; position within a file (169 section 3.3.3 item 3); and a
   rebase changing what an unchanged hunk means through surrounding changes
   on main. CI and the review run again on the new head either way; only
   the owner's confirmation is not asked again.
5. A registration with `tree: null` binds no such act: an owner act on it
   is refused `subject-not-readable`, a delegated one `delegate-is-author`.

`spec.ratify` and `spec.complete` bind the `spec.md` bytes as the table
says and carry no `content`.

Every subject's `repository` is the pinned `RepositoryId`. A change with
two reasons, such as a spec arriving approved and complete, needs two cell
acts, where spec 133 R-4 lets one signature admit both; one version 1 or 2
SSH signature still admits both. A skipped release-candidate review has no
verdict to bind, so it is admitted only by an SSH signature until the
platform gives `review.exception` a value for it.

A `spec.ratify` act binds the draft's bytes and nothing else the pull
request changes, so it admits a ratification only in spec 130's shape; any
other ratification pull request needs an SSH signature.

### 3.6 A delegated act

Off unless `governance.cell_acts.delegated` is declared (R-4). Then ci-gate
admits a delegated `spec.ratify`, `spec.complete` or `review.exception`,
never `repository.authority` (a 021 B-2 floor kind), only when all of these
verify, from the pinned credentials, in the bundle of section 3.8:

1. **The policy chain** (021 B-7 item 1): each link from the first carries
   an owner assertion over its digest under a pinned credential, `previous`
   links them, and the act's `policy` digest is the latest link. A link that
   is exactly `strict` with no overrides needs no assertion when its act is a
   `policy.reset` naming the link it replaced; the gate then rebuilds no
   record for it, and the latency entries it drops are no loosening without
   one. The same link confirmed by a `policy.set` is judged as any other.
2. **The disclosure** (B-9): each loosening link's act bytes carry the
   digest of section 3.6.1's record, rebuilt from that link, its
   predecessor and the overrides in force under the predecessor.
3. **The mode**: the latest link, with its repository override, names
   `delegate(<principal>, <delegation>)` for the act's kind on the pinned
   `RepositoryId`.
4. **The grant** (B-7 item 2): its owner assertion, its scope, its expiry at
   the act's `issued_at`, and no carried `delegation.revoke` naming it.
5. **The delegate's signature** over the act bytes by the key the grant
   names (B-7 item 3).
6. **The root**: the chain is one grant deep and the grant's assertion is
   by a pinned owner credential: the depth and human root of spec 170
   section 3.3 conditions 4 and 5, with the owner's key pinned in
   `cell_acts` (021 O-8) where 170's envelope reads spec 035's root set.
7. **Freshness** (021 O-10): the act is at most 24 hours newer than the
   issuer-signed chain checkpoint the bundle carries.
8. **Evidence** (B-7 item 4, 021 B-4), for `spec.complete` and
   `review.exception`: spec 170 section 3.4's records, bound to the head's
   tree, a record that names a host signed by a host key the root set
   enrols, a record the cell produced signed by the issuer, the root set
   carried in the bundle and equal to `cell_acts.root_set`.
9. **The issuer** (B-7): the record's issuer signature verifies under the
   issuer root in that root set. It is checked and proves nothing by
   itself.
10. **The binding**: a delegated `review.exception` names the head's git
    tree oid, with no carry-over across a rebase (section 3.5); a delegated
    `spec.ratify` or `spec.complete` binds the `spec.md` bytes as an owner's
    does.

Any failure, or any input absent, admits nothing. The review-exception job
and its Environment are unchanged (169 section 3.4 rule 3): where the
Environment names a reviewer, a delegated act admits nothing until that
reviewer approves the run.

What the gate cannot know (021 section 3.7): a revocation or policy link
the bundle omits. A compromised cell can omit them; the bound is the
grant's expiry (021 O-6, 30 days) and rule 7.

A `recorded` act (021 section 3.7, last rule) is verified by the issuer's
signature under that root set and the policy chain only. No reason ci-gate
requires maps to a `recorded` kind at revision 50 (`register.entry` is the
only one), so none is admitted; the rule is stated so a later reason
inherits it.

### 3.6.1 The disclosure record the gate rebuilds

Platform 021 section 3.10 owns this form; this is how the gate reads it,
as it stands on statecrafting/statecraft main at cad770eb. The record is canonical
DAG-CBOR (platform spec 003 B-1, the encoding of every policy link), and
its digest is BLAKE3-256 over its bytes; that digest is the `disclosure`
member of the act bytes (009 B-1). The card's text is a rendering of the
record and is not hashed.

```text
{ form: "statecraft/policy-disclosure/v1",
  tenant,
  previous: { tenant: <digest> | null,
              override?: { repository: <id>, digest: <digest> | null } },
  policy: <the new link's digest>,
  items: [ { scope, kind, change }, ... ] }
```

1. A digest is 64 lowercase hex text; a repository id is text.
2. `scope` is `"tenant"`, `{ repository: <id> }` or
   `{ left_behind: <id> }`; `kind` is the act kind's wire string.
3. `change` has exactly one member: `{ mode: { from, to } }`, each mode
   `"owner"`, `"recorded"` or `{ delegate: { principal, delegation, cap,
   distinct, critical } }`, `cap` a uint or `null` for none, `distinct` and
   `critical` booleans, `false` where the link omits them;
   `{ cap: { from: uint, to: uint | null } }`; `{ lifetime: { from, to } }`,
   reserved and never produced in version 1, so a record holding one is
   malformed; `{ preset: { from, to } }`; `{ distinct_dropped: true }`;
   `{ critical_dropped: true }`; `{ latency: { from, to } }`, each side the
   kind's `{ limit, targets }` (platform 022 B-2) as the link carries it and
   `to` `null` when the entry is removed. A kind that emits a `mode` item emits no
   `cap`, `distinct_dropped` or `critical_dropped` item; those three appear
   only when both sides are `delegate` with the same principal and
   delegation.
4. Order: scope (`"tenant"`, then each `repository`, then each
   `left_behind`, ids bytewise), then kind bytewise, then the change's tag
   bytewise. No two items share all three.
5. A loosening is a mode moving up `owner` < `delegate` < `recorded`; a
   delegate's principal or delegation replaced; a cap raised or removed;
   `distinct` or `critical` dropped; a looser preset in any cell of 021
   section 3.6; an override a new tenant link leaves behind; a latency entry
   removed, its limit raised, or an `owners` or `{ owner }` target dropped or
   moved later in its list, also when the same change tightens it elsewhere.
   A kind's latency is the override's entry if it holds one, else the tenant
   link's, and an entry of an override left behind is compared with the new
   tenant link's, in scope `left_behind`. A cap added or lowered, `distinct`
   or `critical` set, or a latency entry added or its limit lowered,
   tightens. Empty `items`
   means no record and no `disclosure` member.
6. The gate rebuilds the record at the link's position in its chain, as
   the platform's reference verifier `PolicySetBinding` does
   (`crates/statecraft-trust/src/authority_chain.rs`, statecrafting/statecraft
   main 4a28a8e0, PR #261). Position decides which links are in force,
   never the latest links, an act's `issued_at` or the act's `policy`
   pair. A tenant link's position is its `previous` plus, for each
   repository, the last override of that repository's chain bound to that
   `previous`; an override that landed under an unchanged tenant head
   counts even when its act was issued after the tenant change's act. An
   override's position is the tenant link its `over` names plus its own
   `previous` while that is bound to the same tenant link, so a stale one
   contributes no item. A `policy.set` act binds its link only when it is
   canonical, decision `set`, for the link's tenant, and its subject names
   exactly that link's repository (none for a tenant link), digest and
   `previous`; and its `disclosure` equals the BLAKE3-256 digest of the
   record rebuilt at that position, or both are absent because the record
   has no items. Anything else is refused `act-not-binding` (021 B-9,
   main cb1f939, PR #251): a wrong digest, a missing digest on a
   loosening, and a digest present on a change that only tightens. An
   override whose `over` moves back to an earlier tenant link than its
   predecessor's has no position, so no act binds it, and it is refused
   `act-not-binding` with no new word
   (platform test
   `b9_an_override_bound_to_an_earlier_tenant_link_than_its_predecessor_binds_to_no_act`).
   The verifier's tests reproduce the shared vector
   `crates/statecraft-trust/tests/vectors/policy-disclosure-v1.json` at
   statecrafting/statecraft main 4478bae0 (PR #245), copied byte for byte:
   file SHA-256 `149713e3059c0dd9e6fd6d5d4cf9533803c52d1b66ce0695a4c9bc75eb700e32`,
   record digest BLAKE3-256
   `64af14ff9002dc005fd0f9a5e3ce088f1f55469ecc934c07ae7f82451ad06ea0`. A
   build that does not reproduce it admits no chain that holds a loosening
   link. They also reproduce `policy-latency-v1.json` beside it, at main
   cad770eb, file SHA-256
   `17cd607b520e54f8dde1a951c6d3bb95af1a6562be794b66fc69ec429b00028d`: its
   accepted link, each refused link with its word, and its disclosure case.

### 3.7 The verifier verb

`statecraft-cli act verify` (R-5) joins spec 006's tree beside the verbs
spec 130 added. It reads the record bundle, the policy file and the
operands ci-gate computed, and answers whether the record admits that
reason, naming the first failing check in 009 section 3.9's and 021's
reason words. It is a binding of the verification spec 130's `spec ratify
--act` already performs, with section 3.4's pinned key in place of the
issuer root.

The gate job installs the release `cell_acts.verifier` names from the
policy at the base, and runs it only after `gh attestation verify` accepts
the asset's build provenance as statecraft-cli's release workflow's. Only
cell acts use it; the SSH path keeps `ssh-keygen`.

### 3.8 The courier and the record

The approval App (169 section 3.2) carries a cell act as it carries a
version 2 record: in `statecraft-owner-act`'s output text, or in a comment,
newest first, at most one hundred candidates (169 section 3.4 rule 1). The
form is one armored block, `-----BEGIN STATECRAFT ACT RECORD-----`, the
base64 of the bundle, `-----END STATECRAFT ACT RECORD-----`. The bundle
holds the attestation (entry, signature, claim and act bytes, 009 section
3.7) and, for a delegate act, the policy links, the grant, the revocations,
the checkpoint, the evidence records and the root set. A block that does
not decode, or is cut short by the field's limit, admits nothing (item 7).
The App's re-post on an unchanged digest (169 section 3.2 rule 4) applies:
a cell act admits again on a new head only as section 3.5 allows, which for
an owner's `review.exception` is an unchanged `content` and `findings`, and
for every other cell act an unchanged tree or `spec.md` digest.

### 3.9 What the platform is asked for

- **Q-1.** Answered by the platform (section 5; PRs #243 and #244): the tree is the
  registered git tree oid, with an owner `review.exception`'s `content`
  and `findings` carry-over of section 3.5.
- **Q-2.** Answered by the platform: the form and both shared vectors, read
  at main cad770eb as section 3.6.1 states them. The form was first settled in
  PR #243 and gained its latency member in PR #336.
- **Q-3.** Say what `spec.complete`'s `verification` digest is over. The
  gate checks only that it is present.
- **Q-4.** Issue the bundle of section 3.8 for an act on a pull request,
  and post it through the approval App (169 section 7, P-2 and P-3).
- **Q-5.** Answered by the platform (section 5): B-6 governs the acts the
  cell records and does not retire the base-pinned SSH path.
- **Q-6.** Answered by the platform (PR #243, 009 section 3.2 and 021
  section 3.5): `verdict` is SHA-256 of the record section 3.5 defines.

### 3.10 The revision

This is spec 169's revision, not another (R-6): 50, as spec 191 has it. `REVISION` is set by
169's change; nothing here takes a number. Without `governance.cell_acts`
the rendering and the gate are 169's byte for byte.

## 4. Out of scope

- The platform half (section 3.9), the approval App and its keys (169).
- Lifting spec 017 B-3 so a delegate principal can exist, and 021 section
  3.8's amendments, before which no delegate act is issued.
- The admission evaluator's delegated decisions (spec 170); this spec
  touches no envelope type.
- Retiring the SSH path, the review-exception Environment or `owner_signers`.
- Merge-queue posting (169 section 6 item 7).

## 5. Resolved decisions

**2026-12-19: the request this spec encodes, as direction.** Platform spec
010 M-7 needs a statecraft-cli profile revision whose gate verifies signed
acts as platform 021 B-6, B-7 and B-9 say, read from platform main at its
commit `445c907` (the B-4 and B-7 evidence binding). The supervising
session asked for a draft that amends spec 169 and is built into its
revision 48, takes its verification rules from 021, states which text wins
(021 for what a valid signed act is, 169 for the courier and check names,
adjusted where the texts show a better split, with the reason), lists each
conflict concretely, and does not contradict spec 170.

**2026-12-19: the platform's answers to Q-1, Q-2, item 1 and the issuer
signature.** Relayed by the supervising session from the platform
orchestrator; the 009 and 021 text is on statecrafting/statecraft main
as PRs #243 and #244.
- **Q-1.** The `tree` of `review.exception` and `repository.authority` is
  the revision's registered git tree oid, format included, not spec 169's
  content digest. Delegated acts and `repository.authority` bind it only;
  an owner's `review.exception` also carries `content` (169 section 3.3's
  digest, cited at its ratification `36a3d525`, with its base branch) and `findings` (the
  digest of the accepted verdict's findings member) and carries over a
  rebase when both are unchanged; the whole list is bound because no
  finding has an identity. `tree: null` is refused `subject-not-readable`
  for an owner act and `delegate-is-author` for a delegated one. Section
  3.5 reads it.
- **Q-2.** The disclosure is a canonical DAG-CBOR record in 021 section
  3.10, BLAKE3-256 over its bytes; section 3.6.1 reads it, with the
  shared vector at main 4478bae0 (PR #245).
- **Item 1.** 021 B-6 governs the acts the cell records and does not
  retire the base-pinned SSH path.
- **The issuer signature.** An owner act is decided by the pinned
  credential and its issuer signature is not checked (B-6); a delegate
  act's issuer signature is checked and proves nothing by itself (B-7); a
  `recorded` act is verified by the issuer signature and the chain only
  (021 section 3.7); B-4's evidence needs a host's enrolled key, or the
  issuer for a record the cell produced.

**2026-12-19: the platform's answer to Q-6.** PR #237 was split into #243
(the delegated path and the subject definitions) and #244 (the owner-held
carry-over of `content` and `findings`). #243 defines `review.exception`'s
`verdict` as SHA-256, as 64 lowercase hex, of the exact bytes of the review
verdict record the repository's gate reads for the head, and takes that
record's definition from this spec's section 3.5. #244 merged as 75353eb8
with the carry-over of section 3.5 rule 3, citing 169's digest at its
ratification, `36a3d525`. Because findings bind as bytes, a carry-over
needs byte-identical findings on the re-review; a later spec on finding
identity can relax that without changing the act's members.

**2026-12-19: the platform's text and vector are on its main.** PR #243
merged as 4e345dd and PR #245 as 4478bae0; section 3.6.1 cites both, adds
021 section 3.10's rule that a kind emitting a `mode` item emits no `cap`,
`distinct_dropped` or `critical_dropped` item, and pins the shared
disclosure vector by its file and record digests. Q-2 is closed.

**2026-12-19: the binding rule for `policy.set`.** Platform PR #251
names `act-not-binding` in 021 B-9, and PR #261, merged as 4a28a8e0,
builds it as the reference verifier `PolicySetBinding`; section 3.6.1
rule 6 states the rule that verifier implements, position included.
Refusing a digest on a tightening-only change is new enforcement from
#251, where B-9 was silent before; the verifier follows it so the gate and
the cell refuse the same acts. This spec is a draft, so the rule is
written into section 3.6.1 before ratification, not amended after it.

**2026-12-25: the platform's latency member, and what else moved.** The
owner's answer of 2026-12-22 was to ratify this draft to its recommendations
only once the platform's latency text is on its main and section 3.6.1 follows
it. It is: PR #336 (bea636a4) gives a policy link an optional `latency` and
the record a `latency` item. Three more points of the platform's text are taken
with it: a `mode` item states the delegate's cap, `distinct` and `critical`; a
`policy.reset` to `strict` carries no disclosure; and `policy-latency-v1.json`
is a second shared vector. `policy-disclosure-v1.json` is unchanged there. The
revision number reads 50, since spec 191 took 49. No item of section 6 changes.

**2026-12-25: items 1 to 8 are answered.** The owner's answer of 2026-12-22
takes every recommendation of section 6, (a) each time, on the condition the
entry above shows is met.

**2026-12-25: a setup plan and the verifier read the pinned credentials with one
parser.** Section 3.3 has the plan refuse a malformed list, and the verifier
refuses the same list when it reads the rendered policy. The managed environment
links the evidence envelope crate for that parser, so a plan cannot render what
the verifier refuses. The crate was already linked through the adapter's
supervisor and depends on no other crate of this workspace.

**2026-12-25: choices the implementing change made where this spec is silent.**
- The verb's reasons are `ratification`, `completion`, `authority-change` and
  `unanswered-findings`, and its operands are section 3.5's values: a digest
  as 64 lowercase hex, a tree as `<format>:<oid>`.
- The record file is the act file of spec 130 section 3.4; `ci-gate` takes it
  out of its armor.
- The policy's member is `rootSet`, by spec 006's naming of JSON keys, for the
  parameter's `root_set`.
- The verb reads no repository, so it answers a ratification's `head` and
  `ci-gate` checks that commit against the base branch.
- An act whose `actor.sub` is not the owner its credential is pinned to, or
  whose subject holds a member beyond its kind's, admits nothing.
- An act that verifies and is not for the reason is `act-not-binding`, an
  `idp` or `session` record `assertion-required`, and a delegate's record
  `delegation-not-admitted` until section 3.6 is built, `delegated` declared
  or not.

**2026-12-25: the delegated path comes in a later release, and this spec stays
in-progress until it does.** Every check of section 3.6 is the verifier's, and
the gate only hands it the record and the policy, so the checks need no later
profile revision. They cannot be finished yet: the platform has not stated the
form of the bundle that carries a delegated act (section 3.9 Q-4), and the
record of a chain's root is not pinned here (spec 179 section 3.2). Until they
are built, no delegated act is admitted, `delegated` declared or not.

**2026-12-29 (the owner): a delegated act is refused when the policy link in
force sets `cap`, `distinct` or `critical` on its kind,** until the platform
settles how each is checked: the bundle does not show whether such a limit is
kept. The word is `delegation-not-admitted` (platform spec 021 section 3.7), an
answer to item 3; a link that does not name the delegate stays `role-not-held`.

**2026-12-28, updated 2026-12-29: the bundle of a delegated act is read, and it
still admits nothing.** The envelope crate reads the platform's form
`statecraft/delegated-act/v1` (its spec 021 section 3.7) and answers each
condition of section 3.6 by itself, for a `spec.ratify`. It gives the answers of
the platform's vector at `a02462064a51df36bb8de4fde49bb574a33b8fc3`: 47 cases, 19
refused whole, one of them a claim whose `delegate.sub` is not the act's actor.
What it chose where this spec is silent:
- `root_set` pins the SHA-256 of the root set's bytes exactly as carried, a
  trailing newline included, not the BLAKE3 digest of spec 035's operator pin.
- No record of item 8 is read yet: a `spec.ratify` asks for none, and an act of
  another kind is refused `delegate-is-author`.
- Nothing calls the reader. `act verify` answers a delegate's record
  `delegation-not-admitted` as before, until items 8 and 10 are built. The
  platform also lets no grant name an act on a pull request yet.

**2026-12-25: the setup parameter's form where this spec is silent.** The
declaration spells the member `root_set` and the policy `rootSet`; each refuses
the other's spelling, so one word is never read in both places. A plan also
refuses a credential whose `alg` is not its key's own algorithm, because the
verifier could never admit an act under it. The parameter alone admits nothing:
the gate reads the policy's `cellActs` only once its own part of this spec is
rendered.

**2026-12-25: choices the gate's part made where this spec is silent.**

- The gate looks for an act in the cell only where it has found no owner's SSH
  signature, and names both when it blocks.
- It reads the act records of the head's `statecraft-owner-act` check runs
  first, then those of the comments, the newest first in each, and tries at most
  one hundred for a reason. An older record that does not answer a reason does
  not stop a later one.
- Three changes have no act besides the skipped review of a release candidate,
  and need the SSH signature: one that carries a waiver, one whose review was
  skipped as oversized or transient, since no verdict exists to name, and a
  change of the completion policy, which moves no spec.
- Findings that review notes answer (spec 068) need no act. In the merge queue
  the notes are read again, by the review script at the base.
- In the merge queue `tree` is the queued pull request's own, and `content` is
  computed over the entry's own change, as spec 169 has it.
- The verifier is installed by a step of its own that never fails the job. When
  the asset is missing, its provenance does not verify, or the commit it was
  built from is not on that repository's `main`, no act in the cell is admitted,
  and the SSH path stands. The gate runs it with none of the job's environment.

**2026-12-25: a ratification's entry names the commit of its act.** Section 3.5
did not say so. The gate refuses one that names another commit, which would
leave a false citation in the spec. It does not compare the ratification record
the entry names: that is the host's own record (spec 130 section 3.5), which the
repository does not hold.

**2026-12-26: the delegated path is built in parts, and the first admits
nothing.** The first part reads one policy link and rebuilds the record of
section 3.6.1 from the links in force where it lands. Which links those are, by
rule 6, who confirmed them, and every other check of section 3.6 come in later
parts. No verb and no gate reads a link until all of them are built, so a
delegated act stays refused, `delegated` declared or not.

**2026-12-28: the second part reads the chain, and still admits nothing.** It
reads the platform's bundle `statecraft/authority-chain/v1`: who confirmed each
link, under the pinned credentials (section 3.6 item 1), whether that act names
the link and what it gives up (item 2, at the position rule 6 states), and which
links are in force at a time. It is held to the platform's
`authority-chain-v1.json`, copied byte for byte from statecrafting/statecraft at
ee085904f4a1b14cc76d6aa62429bff30db345d5, file SHA-256
`d339fa99a7a758812d4c8ba95f96ff1ad1c3d397e6d15b5bace225a38d82e394`: 37 cases, each
with its reading or its refusal word. Three choices where this spec is silent:

- A bundle is accepted whole or refused whole, with one word.
- A confirming act must have every member spec 130's reader asks of an act; one
  that lacks any is `act-malformed`.
- `rehearsal`, which a `policy.set` may cite, is accepted in its form and not
  followed: no link names it.

Items 3 to 10 come in later parts, and no verb and no gate reads a chain until
then.

**2026-12-31: preset version 2 is read.** Platform main f7bd2c78 (#507) lets a
link name preset version 1 or 2, a label on the same modes. Any other refuses
the link whole. Its third shared vector, `policy-preset-v2.json`, is copied
byte for byte; the two before it are unchanged.

**2027-01-02: five more kinds are read.** Two `change.*`, three `host.*`; like `admission.set`, the
owner's alone and in no preset.

## 6. Open for the owner

Nothing is open: items 1 to 8 are answered in section 5 and kept as written.

1. **The SSH desk path beside the cell act.**
   (a) Keep both: a cell act by section 3.4, the SSH statements as spec 169.
   (b) Retire the SSH path for any repository that declares `cell_acts`,
   reading 021 B-6's "only" literally.
   **Recommendation:** (a). The platform agrees (section 5): B-6 governs
   the acts the cell records and does not retire the base-pinned SSH path,
   which never passes through the cell, and the owner kept that path on
   2026-12-19.
   **Consequence:** two admitting forms in one revision; with (b), the desk
   needs a passkey ceremony for every act and an SSH signature admits
   nothing once `cell_acts` is declared.

2. **What a change's act binds** (the platform's answer to Q-1, section
   3.5, decided with PRs #243 and #244).
   (a) The platform's split: the git tree oid for every act, with an
   owner's `review.exception` carried over a rebase when its `content` and
   `findings` are unchanged; `repository.authority` and every delegated
   act on the tree only.
   (b) The tree oid only, for every act, owner `review.exception` included.
   **Recommendation:** (a). Without the carry-over, other people's merges
   void an owner's phone approval of findings, the stall the owner named
   on 2026-12-18. This departs from this item's earlier recommendation for
   `repository.authority`, which was 169's content digest over the
   authority set: the platform binds that floor kind to the tree only, so
   a rebase needs a new act, which is the right cost for a floor kind.
   **This loosens a tree-only binding**, though not spec 169's own: an
   owner's exception admits a head the owner did not see, within section
   3.5 rule 4's disclosed limits.
   **Consequence:** with (b), every rebase of a change with accepted
   findings needs a new phone confirmation.

3. **One act per reason.**
   (a) A cell act is typed, and a change with two reasons needs two.
   (b) One cell act admits every reason, as one SSH signature does.
   **Recommendation:** (a). 021 B-5 types every act, and a typed act cannot
   be reused for a reason the owner did not decide.
   **Consequence:** a spec arriving approved and complete takes two phone
   confirmations, or one SSH signature.

4. **The verifier.**
   (a) `statecraft-cli act verify`, at the release the base pins, its build
   provenance verified before use (section 3.7).
   (b) A verifier in the rendered script, from tools on the runner.
   **Recommendation:** (a). BLAKE3, DAG-CBOR and COSE are not on a runner,
   and the code already exists in this product (spec 130).
   **Consequence:** a new CI dependency for cell acts, beside 169 item 9's
   `ssh-keygen`; a project gains cell acts only once a release carries the
   verb. With (b), the script carries its own decoder and hash.

5. **The delegated path.**
   (a) Specify it now, off unless `delegated` is declared (section 3.6).
   (b) Leave it out; spec 169 section 3.4 rule 4 stands.
   **Recommendation:** (a). M-7 asks for it, and switched off it changes
   nothing.
   **This weakens a control when declared:** a ratification, a completion
   or an exception for findings is then admitted with no signature by the
   owner at the time, only by the owner's earlier grant and policy links.
   `repository.authority` is never delegated, and nothing is admitted until
   017 B-3 lifts.
   **Consequence:** with (b), M-7 stays partly missing and a later spec
   adds the path.

6. **Where the issuer's root is pinned.** The rule is the platform's
   (section 5): an owner act is decided by the pinned credential alone;
   a delegate act's and a `recorded` act's issuer signature is checked, as
   is a cell-produced evidence record's.
   (a) In the version 3 root set `cell_acts.root_set` pins by digest, the
   set that also enrols host keys and that spec 170 reads (section 3.3).
   (b) A separate issuer public key in `cell_acts`, beside `root_set`.
   **Recommendation:** (a). One pinned set covers the issuer and the host
   keys B-4's evidence needs, and rotates by the root ceremony it already
   has.
   **Consequence:** a repository that declares `delegated` must also pin
   `root_set`, and a new issuer key reaches the gate only through a new
   root set and an authority change to its digest; with (b), a second
   pinned key and its own rotation.

7. **A record larger than the carrier.**
   (a) It admits nothing; the platform keeps bundles within the field.
   (b) The gate fetches the bundle from the pinned cell by its digest.
   **Recommendation:** (a). It fails closed, and the gate keeps no network
   path to the cell.
   **Consequence:** a delegate act with many cited records may not fit and
   needs the owner's own act; the limit is measured with 169 item 7's
   throwaway repository.

8. **Two credentials per owner.**
   (a) Enforced: a plan naming an owner once is refused.
   (b) Advised only.
   **Recommendation:** (a), as 021 O-8 decided.
   **Consequence:** an owner with one passkey cannot declare `cell_acts`
   until a second is registered.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows a_cell_act_record_
cargo test -p statecraft-home --locked --test setup_workflows a_delegated_act_
cargo test -p statecraft-home --locked --test setup_upgrade the_cell_acts_parameter_
cargo test -p statecraft-cli --locked --test act_verify
```
