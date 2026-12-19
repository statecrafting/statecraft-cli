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
    anchor: "3-5-the-setup-profile"
  - id: "R-2"
    kind: requirement
    text: "The version 2 statement is five newline-ended lines: statecraft reserved act v2, repository: <owner>/<name>, pull-request: <number>, base: <base branch name>, content: sha256:<64 lowercase hex>, where the digest is computed by section 3.3's one invocation; it is signed under the namespace statecraft-reserved-act and verified against governance.owner_signers exactly as spec 141 verifies a version 1 signature, flags byte included."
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
    anchor: "3-5-the-setup-profile"
  - id: "R-5"
    kind: requirement
    text: "Every plan carries a revision 48 line among its obligations; a revision 47 project upgrades in one ordinary plan in which ci-gate.sh and the CI workflow (which gains checks: read on the gate job) are the only templates that change beyond the revision and identity they name; a project that declares no governance.approval_app keeps exactly one required check."
    anchor: "3-6-the-revision-and-the-transition"
  - id: "V-1"
    kind: verification
    text: "With throwaway keys made in the test, the rendered gate admits a version 2 record read from a check run and from a comment for the computed digest, admits it again on a new head whose digest is unchanged, and refuses it for a changed digest, another base branch, pull request or repository, another namespace, an unpinned key, a security-key signature with user presence clear, a record whose claimed digest differs from the computed one, and a passing statecraft-owner-act check run with no verifying record; version 1 behaves as spec 141; doctor reports the second required check and an authoring App bypass actor; a revision 47 project upgrades."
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

1. A separate approval App, run by the platform (request P-3), posts one
   check run named `statecraft-owner-act` on every head of every pull
   request. "To create a check run, you must use a GitHub App", and the run
   names its App in `app` (`/en/rest/checks/runs`, read 2026-12-18).
2. Where the base's rules need no owner act, it concludes `success`, title
   `not-required`; where they do, `success`, title `verified`, with the act
   record in its output `text` byte for byte, as spec 062 section 3.1 rule 2
   carries a review record; with no record, `failure`, title
   `awaiting-owner-act`.
3. The act record, issued by the cell (request P-2), holds the version 2
   statement, the owner's armored signature over it, and its ledger digest.
   The App verifies it before posting; to ci-gate that is advisory.
4. **Re-posting on rebase.** On each new head the App recomputes section
   3.3's digest and, when it equals an act record's for that pull request
   and base branch, posts the same record again. Nothing is re-signed.
5. Every post is a ledger entry (pull request, head, check run id, record
   digest), so a `verified` run with no act record is found offline.

### 3.3 The content digest and the statement

The act binds the change, not a commit. The digest is SHA-256 over the
exact output of

```text
git diff --no-ext-diff --no-textconv --no-renames --binary --full-index --no-color <merge-base> <head>
```

with `<merge-base>` the merge base of the head and the base branch, run with
no repository or user git configuration. A rebase that replays the same
patch onto a moved base keeps the digest; any changed line, mode, binary
blob or file changes it, and so does a moved base that changed a file the
patch touches, since `--full-index` names the pre-image blob (section 6
item 3). The statement is R-2's five lines, signed with
`ssh-keygen -Y sign -n statecraft-reserved-act` by a key
`governance.owner_signers` pins. The version 2 header keeps a version 1
signature from ever verifying as version 2, and the reverse.

### 3.4 What ci-gate verifies

1. Where ci-gate requires the owner's signature (spec 119 section 3.3, the
   completion rules of specs 133 and 134, ratification under spec 024
   section 3.5), it admits the act on a version 1 signature for the head, as
   today, or on a version 2 signature. It looks for the latter in the
   output of every `statecraft-owner-act` check run on the head, newest
   first, then in the comments, at most one hundred candidates in all.
2. It builds the statement itself: the repository, the pull request number
   from `GITHUB_REF`, the base branch from the event, and the digest it
   computes by section 3.3. A record's own statement and claimed digest are
   ignored; the signature verifies against ci-gate's statement or not at
   all. Keys come only from the policy at the base; spec 141's flags check
   applies unchanged.
3. ci-gate never reads which App posted a run or a run's conclusion (I-1),
   as spec 119 I-1 never reads who posted a comment. The review-exception
   job and its Environment are unchanged.

### 3.5 The setup profile

1. `governance.approval_app` (R-1) declares the approval App. Declared, the
   remote desired state requires a second check, `statecraft-owner-act`,
   with the App's id as its source, beside `ci-gate` from GitHub Actions.
2. `doctor --remote` compares that check by name and App identity (spec
   012 section 3.3 rule 1), and reports as `drifted` an id listed in the
   optional `remote.authoring_apps` that is a default-branch ruleset's
   bypass actor (R-4).
3. The gate job of `statecraft-ci.yml` gains `checks: read`, to list the
   head's check runs. No other permission changes.

### 3.6 The revision and the transition

`REVISION` in `crates/statecraft-home/src/setup.rs` is 46; draft 166 takes
47 and draft 167 none, so this is 48. A revision 47 project upgrades in one
ordinary plan changing only `ci-gate.sh` and `statecraft-ci.yml` beyond the
revision and identity. Without `governance.approval_app` revision 48 only
adds version 2 acceptance; declaring it adds the required check (section 6
item 6).

### 3.7 The gate design that needs no Enterprise feature

1. `ci-gate` stays required from GitHub Actions and verifies the record
   against the base's policy and keys.
2. `statecraft-owner-act` is required with the approval App as expected
   source: "you can select an app as the expected source of status
   updates", and "if the status is set by any other person or integration,
   merging won't be allowed"; the REST field is `integration_id`
   (`/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets`;
   `/en/rest/repos/rules`; read 2026-12-18). An edited workflow reports as
   GitHub Actions and cannot stand in.
3. The App's key alone does not approve: `ci-gate`, judged by the base,
   still needs a pinned signer's signature over the change. Key plus a
   workflow edit could; the key is held sign-only in the cell (section 6
   item 1), and the ledger exposes a `verified` post with no act record;
   the record verifies offline from the statement, signature and base keys.

**Minimum plan.** Required checks, and a check pinned to an App source, are
offered on public repositories on Free and on public and private ones on
Pro, Team and Enterprise Cloud (draft 167 section 3.1, read 2026-12-18). So:
Free public, Pro personal private, Team organization private. No Environment
reviewer (public only below Enterprise) and no merge queue (private needs
Enterprise Cloud) is used; strict checks stand in for the queue. Private on
Free is report-only, as draft 167 states.

## 4. Out of scope

- The platform half (section 7), a delegated act (section 6 item 8), and
  merge-queue posting (section 6 item 7).
- Retiring the review-exception Environment or the version 1 statement.
- Admin bypass, and creating or installing the Apps (spec 012 section 3.4).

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

**2026-12-18 (drafting): every new GitHub fact is the documentation's.**
Each cites the page read on 2026-12-18; what the pages left open is section
6 item 7. The check runs page says a run needs a GitHub App, while
about-status-checks (`/en/pull-requests/.../about-status-checks`) says users
with push access "can create both checks and commit statuses"; the design
holds either way, since another source fails the pin and ci-gate ignores it.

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
3. **The content digest.** Options: (a) the head's tree id, which changes
   on any rebase over a moved base; (b) section 3.3's diff against the merge
   base; (c) `git patch-id`, which ignores whitespace and line numbers.
   Recommendation: (b). Consequence: an unchanged patch on a new base keeps
   its act; a semantic conflict with the new base is caught by strict
   required checks re-running `ci-gate`, not by the act.
4. **Whether the SSH-signed version 1 exception stays.** Recommendation:
   keep it, with the App posting `verified` for it too. Consequence: two
   statement forms in the gate; the owner's act needs no cell, though the
   required App check still waits for the App.
5. **Minimum plan.** Recommendation: Team (organization private), Pro
   (personal private), Free (public), report-only below (section 3.7).
   Consequence: nobody needs Enterprise; private Free is told it reports.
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
8. **A delegated act.** Platform draft 021 B-6 and B-7, as relayed, let the
   delegation chain stand behind an act; spec 161 counts nothing submitted
   under a delegation as a decision. Recommendation: only a pinned owner
   signer's signature until 021 is ratified, then a separate amendment.
   Consequence: delegated runs still need the owner to sign.
9. **What ci-gate verifies in a record.** Options: (a) an SSHSIG by a
   pinned owner signer (a phone passkey is one, spec 141), as section 3.3;
   (b) the platform's act envelope, with a pinned verifier in CI.
   Recommendation: (a). Consequence: no new CI dependency; the cell must
   obtain an SSHSIG from the owner, not only its own act format.

## 7. Requests to the platform

1. **P-1 Runner mapping.** Map each authoring App installation to one host's
   runner or service principal, and mint its installation tokens narrowed
   to one repository and to contents and pull-request permissions.
2. **P-2 Act records.** Issue an act record for the owner's act on a pull
   request: section 3.3's statement, the owner's SSHSIG over it by a pinned
   signer, and the record's ledger digest, retrievable by digest offline.
3. **P-3 The approval App.** Operate it in the cell: post section 3.2's
   check run on every head, re-post on an unchanged digest, never post
   `verified` without an act record, and record each post in the ledger.
4. **P-4 Key custody.** Hold both Apps' private keys sign-only, with two
   live keys for rotation, and state the custody in the platform's own spec.
5. **P-5 Delegated acts.** State, under 021 B-6 and B-7, the delegated act
   record's form so this gate can verify it offline (section 6 item 8).

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows an_owner_act_record_
cargo test -p statecraft-home --locked --test setup_workflows the_content_digest_
cargo test -p statecraft-home --locked --test remote_desired_state the_approval_app_check_
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_seven_project_upgrades_to_revision_forty_eight
```
