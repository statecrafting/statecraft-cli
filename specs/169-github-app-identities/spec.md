---
id: "169-github-app-identities"
title: "Setup profile revision 48: agents author as GitHub App identities, and an approval App carries the owner's act record to the pull request as a required check that ci-gate still verifies itself"
status: approved
implementation: complete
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
extends:
  # The two templates, the revision and its line, the setup parameters, the
  # desired-state comparison, and their tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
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

1. Each host authors as one GitHub App (section 5), mapped to its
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
   and base branch, and the new merge base descends from the act's, posts
   the same record again. Nothing is re-signed.
5. Every post is a ledger entry, so a `verified` run with no act is found.
6. Where a version 1 signature for the head admits the act (section 3.4),
   the App posts `verified` for it too, with that signature as its record.
7. The App is granted both `checks: write` and `statuses: write`, and
   concludes only `success` or `failure`, never `neutral`. Whether a
   ruleset source needs `statuses: write` for a check run, and whether
   GitHub sends the App merge-group events, are measured on a throwaway
   repository before the implementing change lands; a queue repository
   may keep its queue off until then (section 5).

### 3.3 The content digest and the statement

The act binds the change, not a commit, and the digest is stable under a
line-number shift. It is `git patch-id`'s notion (per file, line numbers
ignored, file order ignored) computed by ci-gate itself, with no whitespace
normalisation and SHA-256 in place of patch-id's summed SHA-1 (section 5).
Its input is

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
3. **Position.** Accepted (section 5): with no context lines, an identical
   removed-and-added run could land elsewhere in the same file with the
   same digest. The App re-posts only when the new merge base descends
   from the act's (section 3.2 rule 4), so a hunk moves only with the base;
   the head is still judged by `ci-gate` and reviewed afresh, and only the
   signature is not re-asked.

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
4. Only a pinned signer's own signature admits the act. A delegation
   chain behind a record admits nothing here, so a delegated run still
   needs the owner to sign, until a later spec amends this (section 5).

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
   acceptance (section 5).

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
   workflow edit could; the key is held sign-only in the cell (section 5),
   the ledger exposes a `verified` post with no act, and the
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

**2026-12-19 (owner's decision): the open items as recommended.** Item 1:
both Apps' private keys are held sign-only in the cell, and hosts get only
installation tokens. Item 2: one App per host, the agent named in the
ledger and in `via`. Item 3: the content digest is section 3.3's SHA-256
form of `git patch-id --verbatim` over the `-U0` input, whitespace kept.
Item 4: the SSH-signed version 1 exception stays, and the App posts
`verified` for it too. Item 5: the minimum plan is section 3.6's, and
nobody needs Enterprise. Item 6: the transition is opt-in, both versions
accepted from revision 48 and the second required check only once
`governance.approval_app` is declared. Item 7: the approval App is granted
both `checks: write` and `statuses: write`, posts only `success` or
`failure`, and (i) and (ii) are measured on a throwaway repository first.
Item 8: only a pinned signer's own signature admits a reserved act until
the amendments it names land. Item 9: ci-gate verifies an SSHSIG by a
pinned owner signer, with no new CI dependency. Item 10: position inside a
file is accepted, the App re-posting only when the new merge base descends
from the act's.

**2026-12-19 (implementation): what section 3.4 leaves to the gate.** The
base branch on a pull request is the runner's `GITHUB_BASE_REF`, so the
workflow gains only `checks: read`. Candidates are the armored blocks of the
`statecraft-owner-act` check runs on the head, newest first, then of the
comments, newest first, one hundred in all, each tried against both
statements. In the merge queue the statement names the queued pull request
and its base branch, and the digest is computed over the group's own change
(its base to its head), so a group whose change is not the signed one is
admitted by version 1 alone. `governance.approval_app` renders as
`parameters.approvalApp`, `{"id": <id>}`; `remote.authoring_apps` is a list
of distinct positive App ids, rendered as `authoringApps` in the desired
state, and an id is drifted when a ruleset on the default branch names it
as an `Integration` bypass actor.

**2026-12-19 (implementation): what doctor reads for an authoring App.**
`remote.authoring_apps` holds 1 to 32 ids. `doctor --remote` reads each
ruleset on the default branch once, by the `ruleset_id` of its rules; a
ruleset whose answer has no `bypass_actors` member (GitHub withholds it from
a credential without admin read) leaves the id `unverified`, never
`matching`, and with no `remote.authoring_apps` the field is no claim.

**2026-12-25: what section 3.2 rule 7 asked to be measured.** The owner measured
it on 2026-12-24 with two throwaway Apps and repositories.

- *(i)* A required check pinned to the App was satisfied by its check run with
  `checks: write` alone, and `statuses: write` changed nothing. A user's token
  could not create a check run, and a user's commit status of the same name
  left the pull request blocked.
- *(ii)* The App receives merge-group events and its check run on the group's
  head let the entry merge. The event needs the `merge queues` read permission,
  which rule 7 does not name.
- A merge queue rule was refused on a repository of a personal account.

So the measurement no longer holds back the implementing changes, and a queue
repository can keep its queue on. Rule 7 stands as decided: it grants
`statuses: write`, which was found unnecessary, and dropping it is the owner's
choice.

**2026-12-25 (implementation): the gate's half is revision 50.** Spec 191
section 3.8 made these additions revision 50, so R-5 and V-1 read as revisions
49 and 50 where they say 47 and 48.

- The gate computes the digest only where it requires the owner's signature. It
  prints the digest, the range it covers and every derived prefix it did not
  exclude, and prints the version 2 statement beside spec 119's signing command,
  so the owner signs what the gate will build.
- Spec 145's guard is copied into `ci-gate.sh` rather than shared with
  `ai-review.sh`, as each template is read at the base on its own.

**2026-12-25 (owner's decision): every diff names submodule entries, in this
revision.** A `.gitmodules` with `ignore = all` keeps a submodule's entry out of
what `git diff` lists. A change could so move a submodule while the gate, the
policy guard, the checks' path selection and the AI review read a diff without
it. Revision 50 gives every diff they take `--ignore-submodules=none`: the entry
is listed as a changed path, shown to the review and part of the content digest.
The owner chose to fix it now. R-5 names two templates that change, and with this
five do: `ai-review.sh`, `gate.sh` and `guard-policy-files.sh` as well.

## 6. Open for the owner

Each item was closed by the owner on 2026-12-19 (section 5) as its
recommendation read; each is kept as a numbered item so references to it
hold.

1. **Where the Apps' private keys live.** Closed: in the cell, sign-only.
2. **App per agent or per host.** Closed: per host.
3. **The content digest.** Closed: section 3.3's SHA-256 patch-id form.
4. **Whether the SSH-signed version 1 exception stays.** Closed: it stays.
5. **Minimum plan.** Closed: as section 3.6.
6. **The transition from 119 and 141.** Closed: opt-in.
7. **What the documentation left unconfirmed.** Closed: both permissions
   granted, only `success` or `failure` posted, (i) and (ii) measured
   first.
8. **A delegated act.** Closed: only a pinned signer's own signature until
   the amendments land.
9. **What ci-gate verifies in a record.** Closed: an SSHSIG by a pinned
   owner signer.
10. **Position inside a file.** Closed: accepted, with the re-post rule of
    section 3.2 rule 4.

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
