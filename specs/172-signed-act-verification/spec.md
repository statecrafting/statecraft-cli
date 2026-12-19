---
id: "172-signed-act-verification"
title: "Setup profile revision 48 verifies the owner's act from the cell by its raw passkey assertion against owner credentials pinned at the base, and a delegated act by its chain, as platform spec 021 B-6, B-7 and B-9 say"
status: draft
implementation: pending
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
  approval App, and built into the same revision 48. The delegated path is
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
obligations:
  - id: "R-1"
    kind: requirement
    text: "The optional setup parameter governance.cell_acts is exactly an object with the members cell, an https origin with no path and no default port; repository, the platform RepositoryId the project maps to; verifier, an exact statecraft-cli release version; credentials, one to sixteen entries each exactly owner, a rauthy subject, id, a base64url credential id, alg, one of -7, -8, -37 and -257, and key, the base64url COSE public key, with every owner named by at least two entries and no id repeated; and optionally delegated, exactly an object whose one member root_set is sha256: and 64 lowercase hex; anything else refuses the plan; it is rendered into the policy as parameters.cellActs and is absent when not declared."
    anchor: "3-3-the-pinned-owner-credentials"
  - id: "R-2"
    kind: requirement
    text: "Where ci-gate requires the owner's act, it also admits a statecraft/human-act/v1 record of platform 009 found where spec 169 section 3.4 finds a version 2 record, only when its assurance is passkey, the act bytes hash to its subject, the act's cell equals the pinned cell, the assertion passes platform 009 section 3.5 steps 1 to 4 (client data, relying-party hash, UP and UV both set, signature) under the pinned credential whose id the assertion names, and the act's kind, decision and subject equal what section 3.5 computes for that reason."
    anchor: "3-4-an-owner-act-from-the-cell"
  - id: "I-1"
    kind: invariant
    text: "ci-gate never takes a credential key, cell origin, RepositoryId, root set or verifier from the record or the candidate, never admits a record whose carried credential key differs from the pinned one, never admits on an idp or session assurance, on the issuer's signature, on a check run's conclusion or on which App or person posted, and never admits a delegated act of kind repository.authority."
    anchor: "3-4-an-owner-act-from-the-cell"
  - id: "R-3"
    kind: requirement
    text: "Each reason ci-gate requires the owner for needs its own cell act: a ratification a spec.ratify deciding approved whose subject.digest is the SHA-256 of the spec.md bytes at the merge base, with the head's file differing from them only as spec 130 R-5 allows; a move to complete a spec.complete whose subject.digest is the SHA-256 of the spec.md bytes at the head; an authority change a repository.authority whose subject.tree is section 3.5's digest over the authority set; unanswered findings a review.exception whose subject.tree is spec 169 section 3.3's digest and whose subject.verdict is the SHA-256 of the review record ci-gate reads for the head; each with subject.repository the pinned RepositoryId; a skipped release-candidate review has no cell act; one version 1 or version 2 signature still admits every reason, as specs 133 and 169 say."
    anchor: "3-5-which-act-each-reason-needs"
  - id: "R-4"
    kind: requirement
    text: "A delegate act admits nothing unless governance.cell_acts declares delegated; then ci-gate admits a delegated spec.ratify, spec.complete or review.exception only after verifying from the pinned credentials each condition of section 3.6: the policy chain's assertions back to the first link, a strict link with no overrides excepted; each loosening link's disclosure digest against the text rebuilt from its two links; the latest link naming delegate for the act's kind and repository; the grant's assertion, scope, expiry at the act's time and absence from the revocations carried; the delegate's signature over the act bytes by the key the grant names; a chain of depth one rooted in a pinned owner; the act no more than 24 hours newer than the carried chain checkpoint; and, for spec.complete and review.exception, spec 170 section 3.4's evidence bound to the head's tree under the root set whose digest the base pins; any condition that fails or cannot be read admits nothing."
    anchor: "3-6-a-delegated-act"
  - id: "R-5"
    kind: requirement
    text: "statecraft-cli act verify <record> --policy <policy> --reason <reason> with the operands section 3.5 names answers admitted with exit 0, or not admitted with exit 1 naming the first failing check, refuses with exit 2 a policy that declares no cellActs, and with --json answers one object; it reads no repository, network, clock or state of its own; ci-gate runs it only at the release the base pins, after gh attestation verify accepts that release's build provenance, and an absent, unverified or failing verifier admits no cell act."
    anchor: "3-7-the-verifier-verb"
  - id: "R-6"
    kind: requirement
    text: "A project that declares no governance.cell_acts renders and is gated at revision 48 exactly as spec 169 alone renders and gates it; one that declares it gains in statecraft-ci.yml only the verifier's install and provenance step, and ci-gate.sh is the only other template that changes."
    anchor: "3-10-the-revision"
  - id: "V-1"
    kind: verification
    text: "With throwaway credentials and an issuer made in the test, the rendered gate admits a passkey record for each reason with the subject section 3.5 computes, including on a new head whose digest is unchanged, and refuses an idp or session record, an unpinned credential, a record carrying another key for a pinned id, UV clear, another cell origin, another RepositoryId, the wrong kind for the reason, a ratification whose head file differs beyond spec 130's shape, one act for a change with two reasons, and an unverified verifier; without delegated it refuses every delegate act, and with it refuses each failing condition of section 3.6 in turn and any repository.authority; a plan refuses a credential list naming an owner once; a project without cell_acts renders as spec 169 alone."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
      - "crates/statecraft-cli/src/commands.rs"
      - "specs/169-github-app-identities/spec.md"
---

# 172: Revision 48 verifies signed acts as platform 021 says

## 1. Purpose

Platform spec 010 item M-7 asks for a statecraft-cli setup profile revision
whose gate verifies every act it consumes as platform spec 021 says: an
`owner` act by its raw passkey assertion against owner keys pinned outside
the cell (B-6), a `delegate` act by the chain from those keys, the
delegate's signature and B-4's evidence (B-7), and a loosening policy change
by its disclosure digest (B-9). No statecraft-cli spec names that revision.

Spec 169 (revision 48) is the nearest: its gate verifies an SSH signature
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
   retiring it would undo an owner decision by inference; section 6 item 1
   asks instead.

### 3.2 The conflicts, and how each is settled

| # | Spec 169 | Platform 021 (with 009 and 010) | Settled |
|---|---|---|---|
| 1 | The owner's act is an SSHSIG under namespace `statecraft-reserved-act` over a text statement (169 R-2) | An owner act is a `statecraft/human-act/v1` record whose raw WebAuthn assertion signs the BLAKE3 challenge of canonical DAG-CBOR act bytes (021 B-6; 009 B-1, B-7) | Both admit: the record by section 3.4, the SSH statement as 169 says (section 3.1 rule 3; item 1) |
| 2 | Keys are SSH public keys in `governance.owner_signers` | Keys are owner credential keys "in the repository's governance profile, where `owner_signers` lives today", at least two authenticators per owner (021 O-8) | A sibling parameter in the same block, two per owner enforced (section 3.3; item 8) |
| 3 | A security-key signer is admitted with user presence alone unless marked `verify-required` (spec 141, kept by 169) | UP and UV both set (009 B-5 step 3) | UP and UV for a cell act; the SSH path keeps 141 (section 3.4) |
| 4 | The statement is untyped: one signature admits every reason a change carries (169 R-3; spec 133 R-4) | Every act is typed and content-bound (021 B-5) | One cell act per reason (section 3.5); one SSH signature still admits all (item 3) |
| 5 | The act binds a content digest that survives a rebase (169 section 3.3) | `review.exception` and `repository.authority` bind "the change's tree digest", which neither 021 nor 009 constructs | Read as 169's digest, over the authority set for `repository.authority`, and requested of the platform (section 3.9 Q-1; item 2) |
| 6 | The statement names `<owner>/<name>` | Subjects name a platform `RepositoryId` (009 section 3.2) | The base pins the `RepositoryId` (section 3.3) |
| 7 | (no ratification form) | `spec.ratify` binds the `spec.md` bytes only, not the pull request's other changes (009; spec 130) | Admitted only for spec 130 R-5's commit shape (section 3.5) |
| 8 | Only a pinned signer's own signature admits; a delegation chain admits nothing "until a later spec amends this" (169 section 3.4 rule 4, item 8) | The gate accepts a delegate act after verifying its chain (021 B-7; 010 M-7) | This is that spec: specified, off unless declared (section 3.6; item 5) |
| 9 | (no disclosure) | The gate rebuilds the disclosure text from two policy links and checks its digest (021 B-9, section 3.10) | Required; no form exists yet, so every chain with a loosening link refuses until it does (section 3.9 Q-2) |
| 10 | The record is the v2 statement, signature and ledger digest (169 section 7 P-2) | The record is 009's attestation, and a delegate act needs its chain, grant, revocations and evidence (021 B-7) | One armored bundle in 169's carriers (section 3.8) |
| 11 | ci-gate verifies with `ssh-keygen`, no new CI dependency (169 section 6 item 9) | BLAKE3, DAG-CBOR and COSE are needed, which no runner tool computes | A pinned, attested statecraft-cli verifier for cell acts only (section 3.7; item 4) |
| 12 | The record is checked by its signature only | "verifying the act record": whether that includes the issuer's signature is unstated | Not checked; the pinned credential is the authority (item 6) |

`review.exception`'s second member, the verdict digest, is new to every
rebase whose review runs again, so that act does not survive a rebase the
way 169's statement does; that follows from 009's subject and is not
changed here.

### 3.3 The pinned owner credentials

`governance.cell_acts` (R-1) sits beside `governance.owner_signers`, which
021 O-8 names as the place. Its `credentials` are the owners' passkeys as
rauthy registered them (009 section 3.5 step 4's algorithms), copied by the
owner, never fetched by the gate. `cell` is the origin an act's `cell`
member must equal, and its host is the relying party (009 section 3.5
step 2). `repository` is the `RepositoryId` the project maps to (spec 121 section
3.6 rule 7, as spec 130 reads it).
Every owner is named by at least two credentials (021 O-8: for example a
phone passkey and a hardware key).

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
signature is not checked (item 6); the act's `not_after` is not compared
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
| authority change (119) | `repository.authority`, `accept` | `tree` 169 section 3.3's digest with the pathspec limited to the authority set the base's policy defines |
| unanswered findings (119) | `review.exception`, `accept` | `tree` 169 section 3.3's digest; `verdict` SHA-256 of the review record ci-gate reads for the head |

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
   links them, and the act's `policy` digest is the latest link; a link
   that is exactly `strict` with no overrides needs no assertion.
2. **The disclosure** (B-9): each loosening link's act bytes carry the
   digest of the text rebuilt from it and its predecessor.
3. **The mode**: the latest link, with its repository override, names
   `delegate(<principal>, <delegation>)` for the act's kind on the pinned
   `RepositoryId`.
4. **The grant** (item 2): its owner assertion, its scope, its expiry at
   the act's `issued_at`, and no carried `delegation.revoke` naming it.
5. **The delegate's signature** over the act bytes by the key the grant
   names (item 3).
6. **The root**: the chain is one grant deep and the grant's assertion is
   by a pinned owner credential: the depth and human root of spec 170
   section 3.3 conditions 4 and 5, with the owner's key pinned in
   `cell_acts` (021 O-8) where 170's envelope reads spec 035's root set.
7. **Freshness** (021 O-10): the act is at most 24 hours newer than the
   issuer-signed chain checkpoint the bundle carries.
8. **Evidence** (item 4, 021 B-4), for `spec.complete` and
   `review.exception`: spec 170 section 3.4's records, bound to the head's
   tree, each signed by a host key the version 3 root set enrols, that root
   set carried in the bundle and equal to the digest the base pins.

Any failure, or any input absent, admits nothing. The review-exception job
and its Environment are unchanged (169 section 3.4 rule 3): where the
Environment names a reviewer, a delegated act admits nothing until that
reviewer approves the run.

What the gate cannot know (021 section 3.7): a revocation or policy link
the bundle omits. A compromised cell can omit them; the bound is the
grant's expiry (021 O-6, 30 days) and rule 7.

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
a cell act whose subject ci-gate computes the same on the new head admits
again.

### 3.9 What the platform is asked for

- **Q-1.** In 009 section 3.2, construct `review.exception`'s and
  `repository.authority`'s `tree` as section 3.5 computes it.
- **Q-2.** In 021 section 3.10, fix the disclosure text's canonical bytes,
  so the gate can rebuild them. Until then every chain with a loosening
  link, which is every chain that delegates, admits nothing.
- **Q-3.** Say what `spec.complete`'s `verification` digest is over. The
  gate checks only that it is present.
- **Q-4.** Issue the bundle of section 3.8 for an act on a pull request,
  and post it through the approval App (169 section 7, P-2 and P-3).
- **Q-5.** Confirm in 021 that B-6 governs acts the cell records and leaves
  a desk SSH signature under the same pinned block admitted (section 3.1
  rule 3), or say it does not, which item 1's option (b) answers.

### 3.10 The revision

This is spec 169's revision 48, not another (R-6). `REVISION` is set by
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

## 6. Open for the owner

1. **The SSH desk path beside the cell act.**
   (a) Keep both: a cell act by section 3.4, the SSH statements as spec 169.
   (b) Retire the SSH path for any repository that declares `cell_acts`,
   reading 021 B-6's "only" literally.
   **Recommendation:** (a). The SSH key is pinned at the base and never
   passes through the cell, which is B-6's threat, and the owner kept it on
   2026-12-19.
   **Consequence:** two admitting forms in one revision; with (b), the desk
   needs a passkey ceremony for every act and an SSH signature admits
   nothing once `cell_acts` is declared.

2. **The `tree` of `review.exception` and `repository.authority`.**
   (a) Spec 169 section 3.3's content digest, limited to the authority set
   for `repository.authority`, and asked of the platform (Q-1).
   (b) The head commit's tree id.
   **Recommendation:** (a). It survives a rebase, so the courier's re-post
   works for these kinds as for 169's statement.
   **Consequence:** until the platform writes Q-1 into 009, the cell builds
   no such act; with (b), every rebase needs a new act.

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
   017 B-3 lifts and Q-2 is answered.
   **Consequence:** with (b), M-7 stays partly missing and a later spec
   adds the path.

6. **The issuer's signature on the record.**
   (a) Not checked: the assertion under the pinned credential decides.
   (b) Checked against an issuer root the base also pins.
   **Recommendation:** (a). 021 B-7 says the issuer's signature "proves
   nothing by itself", and a forged record still needs the owner's
   authenticator.
   **This is a weakening if B-6's "the act record" means its issuer
   signature too:** the gate then skips a check that adds nothing the
   pinned key does not prove.
   **Consequence:** no issuer root in the policy; with (b), a new pinned
   root and its rotation.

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
