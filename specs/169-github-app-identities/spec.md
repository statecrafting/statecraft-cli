---
id: "169-github-app-identities"
title: "Setup profile revision 48: agents author as GitHub App identities, and an approval App carries the owner's act record to the pull request as a required check that ci-gate still verifies itself"
status: draft
implementation: pending
created: "2026-12-18"
summary: >
  Amends specs 002, 012, 119 and 141. Revision 48 adds a content-bound owner
  act (a signed statement over the repository, pull request, base branch and
  a digest of the change), carried from the cell's ledger to the pull request
  by an approval GitHub App as a check run that is required with the App as
  its expected source. ci-gate verifies the record itself, so neither the
  App's key nor a workflow edit alone admits an act. Hosts author as GitHub
  Apps. Needs required checks only: Free public, Pro or Team private.
amends:
  - "002-environment-lifecycle"
  - "012-remote-desired-state"
  - "119-signed-owner-exception"
  - "141-owner-signers-required"
depends_on:
  - "001-boundaries-and-authority"
  - "002-environment-lifecycle"
  - "012-remote-desired-state"
  - "024-review-budget-and-ratification"
  - "119-signed-owner-exception"
  - "133-mechanical-completion-rule"
  - "134-delivery-completion-narrowed"
  - "141-owner-signers-required"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The optional setup parameter governance.approval_app is exactly an object with one member id, a positive integer GitHub App id; anything else refuses the plan; it is rendered into the policy as parameters.approvalApp and into the remote desired state as a second required check, statecraft-owner-act, from that App id, and both are absent when it is not declared."
    anchor: "3-5-the-setup-profile-and-the-revision"
  - id: "R-2"
    kind: requirement
    text: "The version 2 statement is five newline-ended lines: statecraft reserved act v2, repository: <owner>/<name>, pull-request: <number>, base: <base branch name>, content: sha256:<64 lowercase hex>, where the digest is section 3.3's: SHA-256 over the -U0 diff from the merge base, excluding spec 145's derived prefixes read at the base, with index lines dropped, hunk headers reduced to @@, file sections sorted and no whitespace normalised; it is signed under the namespace statecraft-reserved-act and verified against governance.owner_signers exactly as spec 141 verifies a version 1 signature, flags byte included."
    anchor: "3-3-the-content-digest-and-the-statement"
  - id: "R-3"
    kind: requirement
    text: "Wherever ci-gate requires the owner's signature under specs 119, 133, 134 and 141, it admits the act when a version 1 signature verifies for the event's head, or when a version 2 signature, read from a statecraft-owner-act check run's output on the head or from a pull-request comment, verifies for the statement ci-gate builds from the pull request, its base branch and the digest ci-gate computes itself; nothing else admits it."
    anchor: "3-4-what-ci-gate-verifies"
  - id: "I-1"
    kind: invariant
    text: "ci-gate never admits on a check run's conclusion, title or source, never reads which App or person posted a record, never takes a key, statement or digest from the candidate or from the record, and never reads the commit author; holding the approval App's private key without a pinned signer's signature over the change admits nothing."
    anchor: "3-4-what-ci-gate-verifies"
  - id: "R-4"
    kind: requirement
    text: "doctor --remote compares the statecraft-owner-act required check by name and App identity under spec 012 section 3.3 rule 1 when governance.approval_app is declared, and reports as drifted a declared remote.authoring_apps id that is a bypass actor of any ruleset on the default branch."
    anchor: "3-5-the-setup-profile-and-the-revision"
  - id: "R-5"
    kind: requirement
    text: "Every plan carries a revision 48 line among its obligations; a revision 47 project upgrades in one ordinary plan in which ci-gate.sh and the CI workflow (which gains checks: read on the gate job) are the only templates that change beyond the revision and identity they name; a project that declares no governance.approval_app keeps exactly one required check."
    anchor: "3-5-the-setup-profile-and-the-revision"
  - id: "V-1"
    kind: verification
    text: "With throwaway keys made in the test, the rendered gate admits a version 2 record read from a check run and from a comment for the computed digest, admits it again on a new head whose digest is unchanged, and refuses it for a changed digest, another base branch, pull request or repository, another namespace, an unpinned key, a security-key signature with user presence clear, a record whose claimed digest differs from the computed one, and a passing statecraft-owner-act check run with no verifying record; a spec-only change keeps its digest across two rebases over a moved register tail (main gained other specs, so the derived registry and index outputs and nearby lines move), and a change to any non-excluded path, a whitespace-only one included, changes it; version 1 behaves as spec 141; doctor reports the second required check and an authoring App bypass actor; a revision 47 project upgrades."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/src/remote_state.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
---

# 169: Setup profile revision 48: GitHub App identities and an approval App courier

## 1. Purpose

1. **Authoring is a person's identity.** Pushes use the operator's
   credential, or in a delegated run (draft 154 section 3.4) tokens of an
   "Agent App" no approved spec defines.
2. **The owner's act is bound to a head.** Spec 119's statement names the
   head commit, so every rebase discards it though the change did not move.
3. **ci-gate can be stood in for.** A `pull_request` run uses the pull
   request's own workflow, and its check comes from GitHub Actions (app
   15368), the source `ci-gate` is pinned to (spec 119 section 4; draft 167
   section 3.1, row 2).

The owner's direction of 2026-12-18 (section 5) answers all three.

## 2. Territory

This spec establishes no file. The implementing change edits `ci-gate.sh`
and `statecraft-ci.yml` under the profile, the revision and parameters in
`crates/statecraft-home/src/setup.rs` and `setup_input.rs`, the comparison
in `remote_state.rs`, and their tests, under an additive `extends` edge on
`crates/statecraft-home/`; a draft declares none. The App service and the
act records are the platform's (section 7).

## 3. Behavior

### 3.1 Authoring identities

1. Each host authors as one GitHub App (section 6 item 2), mapped to its
   runner or service principal (request P-1), with contents and
   pull-request write and nothing more; never a ruleset bypass actor (R-4).
2. A host holds no App private key, only installation tokens: one hour,
   narrowable to listed repositories and permissions
   (`/en/apps/.../generating-an-installation-access-token-for-a-github-app`,
   read 2026-12-18), held as spec 051 holds the provider token.
3. **The authoring identity is never evidence.** ci-gate reads no author,
   committer or pushing App (I-1); spec 150's commit key stays the ledger's
   signature. GitHub verifies a bot's commit only when made through the API
   as the App with no custom author, committer or signature
   (`/en/authentication/.../about-commit-signature-verification`, read
   2026-12-18); a git-pushed commit is not claimed to show verified.

### 3.2 The approval App is a courier

1. A separate approval App, run by the platform (request P-3), posts a
   check run `statecraft-owner-act` on every pull request head; only a
   GitHub App can create one (`/en/rest/checks/runs`, read 2026-12-18).
2. Where the base's rules need no owner act, it concludes `success`, title
   `not-required`; where they do, `success`, title `verified`, with the act
   record in its output `text` byte for byte, as spec 062 section 3.1 rule 2
   carries a review record; with no record, `failure`, title
   `awaiting-owner-act`.
3. The act record (request P-2) holds the version 2 statement, the owner's
   armored signature and its ledger digest; the App's own check is advisory.
4. **Re-posting on rebase.** On each new head the App recomputes section
   3.3's digest and, when it equals an act record's for that pull request
   and base branch, posts the same record again. Nothing is re-signed.
5. Every post is a ledger entry, so a `verified` run with no act is found.

### 3.3 The content digest and the statement

The act binds the change, not a commit, and the digest is stable under a
line-number shift. It is `git patch-id`'s notion (per file, line numbers
ignored, file order ignored) computed by ci-gate itself, with no whitespace
normalisation and SHA-256 in place of patch-id's summed SHA-1 (section 6
item 3). Its input is

```text
GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null git -c core.quotePath=true \
  -c diff.noprefix=false -c diff.mnemonicPrefix=false -c diff.relative=false \
  diff --no-ext-diff --no-textconv --no-renames --binary --full-index \
  --no-color -U0 <merge-base> <head> -- . ':(exclude)<prefix>' ...
```

with `<merge-base>` the merge base of the head and the base branch, and one
`:(exclude)` per generated prefix of section 3.3.1. `-U0` leaves no context
line to move. The output is split into file sections, each starting at a
`diff --git ` line; in each, every `index ` line is dropped and every hunk
header (`@@ -a[,b] +c[,d] @@` and any text after it) is replaced by the two
bytes `@@`; no other byte changes. The sections are sorted bytewise and
joined, each line LF-terminated, and the digest is SHA-256 of the result.
Measured with git 2.54 on 2026-12-18: under `-U0`, `git patch-id
--verbatim` is unchanged by a base that inserts lines above a hunk or
edits a line three below it; under the default `-U3` the latter changes it.

### 3.3.1 What the digest excludes

Exactly the derived prefixes of spec 145 section 3.1 (revision 44), read at
the base as the review reads them and admitted by its section 3.2 guard:
the `[layout]` `derived_dir` of `spec-spine.toml` (`.derived` when none is
declared; here `.statecraft/derived/`), and the `outputDir` of the export
request named by each `reference check` entry of `parameters.extraChecks`
in the policy at the base. Each is regenerated from signed sources and
judged by an existing required check, not signed: the derived directory by
the freshness check of `spec-spine check` in the governance job, a
reference output by its `reference check`, both aggregated by `ci-gate`.
`review.exclude`'s hand-listed prefixes are not excluded: no required
check is known to judge them. Nothing is read from the candidate, so a
change that moves `derived_dir` or an `outputDir` is digested as it stands.

### 3.3.2 The statement

R-2's five lines, signed with `ssh-keygen -Y sign -n
statecraft-reserved-act` by a key `governance.owner_signers` pins. The
version 2 header keeps a version 1 signature from verifying as version 2,
and the reverse.

### 3.3.3 What an attacker gains, and what is closed

1. **Excluded paths.** A generated file's bytes are not signed. A forged
   one fails the freshness or reference check, which recomputes it from
   the signed specs and sources. If the candidate edits that check instead,
   the edit lies in `scripts/`, `.github/` or the policy, which spec 145's
   guard never excludes, so it is inside the digest; the base's rules call
   it an authority change, and the owner signs that edit or nothing merges.
2. **Whitespace.** Closed: no whitespace is normalised, so a Makefile tab,
   YAML or Python indentation, a here-doc or a Markdown code block that
   changes meaning by whitespace alone changes the digest.
3. **Position.** Open: section 6 item 10.

### 3.4 What ci-gate verifies

1. Where ci-gate requires the owner's signature (specs 119, 133, 134, and
   ratification under spec 024 section 3.5), it admits a version 1
   signature for the head, as today, or a version 2 signature found in a
   `statecraft-owner-act` check run's output on the head or in a comment,
   newest first, at most one hundred candidates.
2. It builds the statement itself: the repository, the number from
   `GITHUB_REF`, the event's base branch and the digest it computes. A
   record's own statement and digest are ignored; keys come only from the
   policy at the base, and spec 141's flags check applies unchanged.
3. It never reads which App posted a run or its conclusion (I-1), as spec
   119 I-1 never reads who posted a comment. The review-exception job and
   its Environment are unchanged.

### 3.5 The setup profile and the revision

1. `governance.approval_app` (R-1), when declared, adds a second required
   check, `statecraft-owner-act`, sourced from that App id. `doctor
   --remote` compares it by name and App identity (spec 012 section 3.3
   rule 1) and reports as `drifted` an id in the optional
   `remote.authoring_apps` that is a default-branch ruleset's bypass actor.
2. The gate job of `statecraft-ci.yml` gains `checks: read`; nothing else.
3. `REVISION` in `crates/statecraft-home/src/setup.rs` is 46; draft 166
   takes 47 and draft 167 none, so this is 48. A revision 47 project
   upgrades in one ordinary plan changing only those two templates beyond
   revision and identity. Without the App declared, 48 only adds version 2
   acceptance (section 6 item 6).

### 3.6 The gate design that needs no Enterprise feature

1. `ci-gate` stays required from GitHub Actions and verifies the record.
2. `statecraft-owner-act` is required with the approval App as its expected
   source; a status "set by any other person or integration" blocks the
   merge, and the REST field is `integration_id`
   (`/en/repositories/.../managing-rulesets/available-rules-for-rulesets`,
   `/en/rest/repos/rules`, read 2026-12-18). An edited workflow reports as
   GitHub Actions and cannot stand in.
3. The App's key alone does not approve, since `ci-gate`, judged by the
   base, needs a pinned signer's signature over the change. Key plus a
   workflow edit could; the key is held sign-only in the cell (section 6
   item 1), the ledger exposes a `verified` post with no act, and the
   record verifies offline from the statement, signature and base keys.

**Minimum plan.** Required checks, and checks pinned to an App source, are
offered on Free for public repositories and on Pro, Team and Enterprise
Cloud for public and private ones (draft 167 section 3.1, read 2026-12-18):
Free public, Pro personal private, Team organization private. No
Environment reviewer and no merge queue is used; strict checks stand in for
the queue. Private on Free is report-only (draft 167).

## 4. Out of scope

- The platform half (section 7), a delegated act (section 6 item 8),
  merge-queue posting (item 7), admin bypass, and installing the Apps.
- Retiring the review-exception Environment or the version 1 statement.

## 5. Resolved decisions

**2026-12-18 (owner's direction, relayed for the owner): GitHub App
identities and an approval courier.** One App identity per agent or host
authors, mapped to the platform's runner or service principal. A separate
approval App carries a verified act record from the cell to the pull request
as a check or comment; it is a courier, never the authority: the gate
verifies the record itself (the owner's passkey assertion against the pinned
owner key set, or the delegation chain, per platform draft 021 B-6 and B-7,
as relayed), and the App's private key alone must not approve. Acts bind
content, and are re-posted after a rebase that keeps the digest. The
evidence stays in the ledger. The gate needs no Enterprise-only feature: a
required check sourced from the App, and a record verifiable offline. The
choices below the direction are section 6's.

**2026-12-18 (drafting): GitHub facts are the documentation's.** Each cites
its page; open ones are section 6 item 7. about-status-checks says users
with push access "can create both checks and commit statuses", against the
check runs page; either way another source fails the pin.

## 6. Open for the owner

1. **Where the Apps' private keys live.** A PKCS#1 RSA PEM; GitHub keeps
   only the public half, keys never expire, an App holds up to 25, and a
   sign-only key vault is advised over an environment variable
   (`/en/apps/.../managing-private-keys-for-github-apps`; the JWT is RS256,
   at most 10 minutes, `.../generating-a-json-web-token-jwt-for-a-github-app`;
   read 2026-12-18). Options: (a) host-held, as spec 051 holds the provider
   token; (b) a sign-only hardware or cloud key store; (c) the cell, in
   (b)'s form. Never an Actions secret: secrets are withheld only from fork
   pull requests (`/en/actions/.../using-secrets-in-github-actions`).
   Recommendation: (c) for both Apps; hosts get installation tokens.
   Consequence: no host or agent can make an approval post; a cell outage
   stops App authoring until it returns.
2. **App per agent or per host.** Recommendation: per host, matching spec
   127's host key and spec 150's commit key; the agent is named in the
   ledger and in `via`. Consequence: fewer Apps to create and install by
   hand; two agents on one host share a GitHub identity.
3. **The content digest.** Options: (a) the head's tree id, changed by
   every rebase; (b) the raw diff from the merge base, changed when the base
   moves near a hunk; (c) `git patch-id --stable`, which also ignores all
   whitespace; (d) `git patch-id --verbatim` over section 3.3's `-U0`
   input, whitespace kept but a sum of SHA-1s; (e) section 3.3's own
   SHA-256 form of (d). Recommendation: (e). Consequence: two
   implementations agree from the stated bytes alone, a rebase that keeps
   the patch keeps the act, and a semantic conflict with the new base is
   left to strict required checks re-running `ci-gate`, not to the act.
4. **Whether the SSH-signed version 1 exception stays.** Recommendation:
   keep it, with the App posting `verified` for it too. Consequence: two
   statement forms in the gate; the owner's act needs no cell, though the
   required App check still waits for the App.
5. **Minimum plan.** Recommendation: as section 3.6. Consequence: nobody
   needs Enterprise; private Free is told the gate only reports.
6. **The transition from 119 and 141.** Options: (a) opt-in: version 1
   and 2 both accepted from revision 48, and the second required check only
   once `governance.approval_app` is declared; (b) a flag day that requires
   the App. Recommendation: (a). Consequence: a repository is unchanged
   until it declares the App, and doctor compares the check from then.
7. **What the documentation left unconfirmed.** (i) The ruleset page says
   the source App "must be installed in the repository with the
   `statuses:write` permission", while the App posts a check run, which
   needs `checks: write`; (ii) whether GitHub sends an App's merge-group
   events, so it can post on a queue head; (iii) whether a `neutral`
   conclusion satisfies a required check. Recommendation: grant both, post
   only `success` or `failure`, measure (i) and (ii) on a throwaway
   repository first. Consequence: a queue repository may need the queue off
   until measured.
8. **A delegated act.** Platform draft 021 B-6 and B-7, as relayed, let a
   delegation chain stand behind an act. Spec 161 section 3.4 counts a
   decision only if (1) it is a human act of assurance `passkey` or `idp`,
   (2) it is bound to the digest of the registration evaluated, and (3)
   "it carries no delegation: nothing submitted under a delegation is a
   decision under any policy version (017 B-5)"; any other counts as none.
   An approval the App posts on a delegate's chain fails (1) and (3): the
   platform's evaluator would count it as no decision for the same change
   while ci-gate merged on it, and an agent the owner delegated could
   approve its own submission. 161 does allow, under `delegator_may_approve`
   (section 3.5), the human delegator's own passkey act on a delegated
   submission; signed by a pinned signer, that is admitted here today. For
   a delegated act to count, platform 017 B-5 must be amended (by 021 B-6
   and B-7 once ratified) and 161 section 3.4 rule 3 amended under a new
   policy version (161 refuses any but 1 and 2), keeping rules 1 and 2.
   Recommendation: only a pinned signer's own signature until then.
   Consequence: delegated runs still need the owner to sign.
9. **What ci-gate verifies in a record.** Options: (a) an SSHSIG by a
   pinned owner signer (a phone passkey is one, spec 141), as section 3.3;
   (b) the platform's act envelope, with a pinned verifier in CI.
   Recommendation: (a). Consequence: no new CI dependency; the cell must
   obtain an SSHSIG from the owner, not only its own act format.
10. **Position inside a file.** With no context lines, an identical
    removed-and-added run could land elsewhere in the same file with the
    same digest. Options: (a) accept it; (b) `-U1`, binding position but
    moving when the base edits a line next to a hunk. Recommendation: (a),
    the App re-posting only when the new merge base descends from the act's.
    Consequence: a hunk moves only with the base; the head is still judged
    by `ci-gate` and reviewed afresh; only the signature is not re-asked.

## 7. Requests to the platform

1. **P-1 Runner mapping.** Map each authoring App to one host's runner or
   service principal, and mint its tokens narrowed to one repository.
2. **P-2 Act records.** Issue an act record for the owner's act on a pull
   request: section 3.3's statement, the owner's SSHSIG over it by a pinned
   signer, and the record's ledger digest, retrievable by digest offline.
3. **P-3 The approval App.** Operate it in the cell: post section 3.2's
   check run on every head, re-post on an unchanged digest, never post
   `verified` without an act record, and record each post in the ledger.
4. **P-4 Key custody.** Hold both Apps' private keys sign-only, with two
   live keys for rotation, and state the custody in the platform's own spec.
5. **P-5 Delegated acts.** State the delegated act record's form under 021
   B-6 and B-7, and its answer to section 6 item 8.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows an_owner_act_record_
cargo test -p statecraft-home --locked --test setup_workflows the_content_digest_
cargo test -p statecraft-home --locked --test setup_workflows the_content_digest_survives_a_moved_register_tail
cargo test -p statecraft-home --locked --test remote_desired_state the_approval_app_check_
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_seven_project_upgrades_to_revision_forty_eight
```
