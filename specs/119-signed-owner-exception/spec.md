---
id: "119-signed-owner-exception"
title: "Setup profile revision 37: an approved owner exception is admitted only with the owner's signature over the pull request and its head"
status: approved
implementation: complete
created: "2026-12-08"
summary: >
  Amends specs 002 and 024. The owner exception is an approval on a GitHub
  Environment, and ci-gate reads only that the review-exception job
  succeeded. On the platform repository that job succeeded with no approval,
  because the Environment named no required reviewer, so the AI review was
  the only gate on a ratification. Revision 37 makes the owner's act
  something ci-gate verifies itself: wherever a rule already requires the
  owner exception and finds it approved, the gate also requires an SSH
  signature, by a key the policy at the base pins, over a statement naming
  the repository, the pull request and its exact head commit. The signature
  is read from the pull request's comments and is judged only by whether it
  verifies. A base whose policy pins no key admits no such pull request.
amends:
  - "002-environment-lifecycle"
  - "024-review-budget-and-ratification"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "001-boundaries-and-authority"
  - "002-environment-lifecycle"
  - "024-review-budget-and-ratification"
  - "068-finding-severity"
  - "113-profile-closed-pipe"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The setup parameter governance.owner_signers pins one to eight SSH public keys, each exactly a listed key type, one space and the key's base64, with no option and no comment; anything else refuses the plan; the keys are rendered into the policy as parameters.ownerSigners, absent when the project pins none, and are read by the gate only from the policy at the base."
    anchor: "3-1-the-pinned-keys"
  - id: "R-2"
    kind: requirement
    text: "The signed statement is four newline-ended lines: statecraft reserved act v1, repository: <owner>/<name>, pull-request: <number>, head: <the head commit>; it is signed with ssh-keygen -Y sign under the namespace statecraft-reserved-act, and a signature over another repository, pull request, head or namespace, or by a key the base does not pin, admits nothing."
    anchor: "3-2-the-statement"
  - id: "R-3"
    kind: requirement
    text: "On a pull request, wherever ci-gate requires the owner exception under the rules it already has (an authority change, a ratification, a review with findings not all answered, a release candidate whose review was skipped) and the exception job succeeded, the gate blocks unless a comment of that pull request carries a signature that verifies for that pull request at the event's head; a pull request that needs no owner exception is read for no signature and its comments are not requested."
    anchor: "3-3-where-the-gate-requires-it"
  - id: "R-4"
    kind: requirement
    text: "In the merge queue, an entry whose recorded owner exception ended success is blocked unless a signature verifies for the entry's pull request at that pull request's head; the record of the job alone admits nothing."
    anchor: "3-3-where-the-gate-requires-it"
  - id: "I-1"
    kind: invariant
    text: "The gate never reads who posted a comment, never prints comment text, and never takes a key from the candidate: a base whose policy pins no key, a key that is not a bare public key, an unreadable comment list, an unreadable pull request number and a missing ssh-keygen each block the pull request that needed the exception."
    anchor: "3-4-what-fails-closed"
  - id: "R-5"
    kind: requirement
    text: "Every plan carries a revision 37 line among its obligations; a revision 36 project upgrades in one ordinary plan in which ci-gate.sh is the only template that changes beyond the revision and identity it names; a declared governance.owner_signers is recorded and kept; the review-exception job, its Environment and every other rule of the gate are unchanged, and no required remote check and no branch-protection authority changes."
    anchor: "3-5-the-plan-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "With a throwaway key made inside the test, the rendered gate passes an authority change, a ratification, unanswered findings and a skipped release candidate when the approved exception is signed for the head, and blocks each with no signature, a signature for an earlier head, another pull request, another repository, another namespace, a key the base does not pin, an unreadable comment list, an unreadable pull request number and a base that pins no key; a signature found among others is accepted; a new head needs a new one; a queue entry is verified again; inverting either new blocking branch is noticed; a revision 36 project upgrades."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
---

# 119: Setup profile revision 37: an approved owner exception is admitted only with the owner's signature

## 1. Purpose

Spec 024 section 3.5 makes a ratification need the owner exception, and
revision 5 does the same for an authority change. The exception is the
`review-exception` job succeeding, and that job succeeds when its
`statecraft-review-exception` Environment lets it run. Whether the Environment
asks anyone is a remote setting the gate cannot read. On the platform
repository the Environment named no required reviewer, the job went green by
itself, and a ratification passed `ci-gate` on the AI review's verdict alone.

The owner's act has to be something the gate checks, not something a remote
setting is trusted to have asked for. This revision adds one check to
`ci-gate.sh`: a signature by a key the repository pins, over the exact head.

## 2. Territory

This spec establishes no file. It changes the `ci-gate.sh` template under
`crates/statecraft-home/profiles/github-actions-rust/scripts/`, the revision,
its obligation line and the `governance.owner_signers` parameter in
`crates/statecraft-home/src/setup.rs` and `setup_input.rs`, and the tests
under `crates/statecraft-home/tests/`, all under the `extends` edge on
`crates/statecraft-home/`. No workflow template changes.

## 3. Behavior

### 3.1 The pinned keys

`governance.owner_signers` is a list of one to eight SSH public keys. Each
entry is exactly a key type, one space and the key's base64: no option before
it and no comment after it. The types are `ssh-ed25519`,
`sk-ssh-ed25519@openssh.com`, `ecdsa-sha2-nistp256`, `ecdsa-sha2-nistp384`,
`ecdsa-sha2-nistp521`, `sk-ecdsa-sha2-nistp256@openssh.com` and `ssh-rsa`.
An empty list, a ninth key, a repeated key or any other text refuses the
plan; a project that pins none omits the parameter.

The keys are rendered into the policy document as `parameters.ownerSigners`,
and the member is absent when the project pins none. The gate reads them from
the policy at the base commit, as it reads every rule, and applies the same
shape test again before it writes each one into the allowed-signers file it
hands `ssh-keygen`, as `owner namespaces="statecraft-reserved-act" <key>`.
The policy is in the authority set, so a pull request that adds, removes or
replaces a key is an authority change and is judged by the keys the base
pins.

### 3.2 The statement

The owner signs these four lines, each ended by one newline:

```text
statecraft reserved act v1
repository: <owner>/<name>
pull-request: <number>
head: <the 40-character head commit>
```

with `ssh-keygen -Y sign -n statecraft-reserved-act`, and posts the armored
signature as a comment on the pull request. A push makes a new head and so a
new statement: every earlier signature then verifies nothing, and the owner
signs again. The namespace keeps a signature made for another purpose, a git
commit or a file, from being read as this approval.

### 3.3 Where the gate requires it

The gate adds no rule for when the owner exception is needed. On a pull
request it sets one flag where its existing rules require the exception job
and find it `success`: an authority change (revision 5), a ratification (spec
024 section 3.5), a review with findings not all answered (spec 068), and a
release candidate whose review was skipped. With the flag set it reads the
pull request's number from the runner's `GITHUB_REF`, requests that pull
request's comments, takes every block between `-----BEGIN SSH SIGNATURE-----`
and `-----END SSH SIGNATURE-----` (ignoring a trailing carriage return and
surrounding blanks on each line), and verifies them newest first, at most one
hundred, against the statement for that number and the event's head. The
first that verifies admits the exception and the gate names the key's
fingerprint. None verifying blocks, and the gate prints the command that
signs that head.

With the flag unset the gate requests no comment and reads no key: a pull
request that needs no owner exception is unaffected.

In the merge queue the review-exception job does not run, and the gate
already reads the exception recorded for the entry's pull request. That job
ends `success` only where a rule required it, so an entry whose recorded
exception is `success` is verified again, over that pull request's number
and head. On a push nothing is verified: the change was judged on its pull
request and in the queue.

The Environment approval is still required. The signature does not replace
it, and neither admits without the other.

### 3.4 What fails closed

Each of these blocks the pull request that needed the exception, naming the
reason:

- the policy at the base pins no key, or pins an entry that is not a bare
  public key;
- the pull request's number cannot be read;
- `ssh-keygen` is not on the runner;
- the comments cannot be read;
- no signature in them verifies.

The gate reads a comment's body and nothing else about it. Who posted it is
not evidence: an agent can post a comment, and cannot make a signature the
pinned key verifies. Comment text goes to files and to `ssh-keygen`, never to
the log.

The first adoption of the profile is not asked for a signature: its base
carries no policy, so the gate already reads the candidate's own policy and
script and says the adoption is reported, not judged.

### 3.5 The plan and the upgrade

Every plan carries a `revision 37:` line among its obligations. A revision 36
project upgrades in one ordinary plan: `ci-gate.sh` is replaced, every other
managed file keeps its bytes apart from the revision and identity it names,
and a recorded parameter is kept. A declared `governance.owner_signers` is
recorded with the selection and rendered into the policy.

Each run reads `ci-gate.sh` and the policy at the base, so the pull request
that adopts revision 37 is judged by revision 36 and needs no signature, and
every later one is judged by revision 37 and the keys that adoption pinned.
The adopting plan therefore declares the keys. A project that adopts revision
37 with none has every pull request that needs the owner exception refused,
the one that would pin a key included.

## 4. Out of scope

- A rule for which changes need the owner. A flip to `implementation:
  complete` and an edit of an approved spec's text reach this gate as they
  reach the owner exception today, through the review's findings; a
  mechanical rule for either is a later amendment (see section 5).
- How the owner keeps the private key. The gate proves a holder of the key
  signed; it cannot prove an agent session had no access to it.
- A candidate that rewrites the workflow so that `ci-gate.sh` never runs.
  Revision 5's limit is unchanged: on a pull request GitHub runs the
  candidate's workflow, and the rule that a workflow change needs the owner
  is itself enforced by the script that workflow runs.
- This repository's and other repositories' adoptions of revision 37, and
  the owner's key. This change pins none.
- Signing tooling. The gate prints the one command; no script is rendered.

## 5. Resolved decisions

**2026-12-07: the owner's decision this spec encodes.** Item 5 of the owner's
decisions of 2026-12-07, in full: "Reserved-act gate (both repositories).
Build a managed-CI check, rendered through statecraft-cli's setup profile,
that requires a signature by the owner's key over the head commit of any
reserved-act pull request, verified against a pinned allowed-signers file.
Plan upgrade and a public repository are rejected. Until it exists,
reserved-act pull requests are not auto-merged; the owner merges them." The
spec arrives `approved` on that decision.

**2026-12-08: a reserved act is a pull request that needs the owner
exception.** The gate has one mechanical definition of the owner's acts, the
rules that require the exception, and this spec attaches the signature to
those rules instead of writing a second list. A ratification and an authority
change are detected from the two trees. A flip to `complete` and an edit of
an approved spec are not: the review reports them as `authority` or
`ratification` findings, which need the exception, and so the signature. A
flip the review does not report is not caught. A mechanical rule for flips
would also refuse spec 085's `delivery` completion, which flips with no
person by a policy the owner committed, so it is the owner's to decide.

**2026-12-08: the allowed-signers file is built from the policy at the
base.** The keys are a setup parameter rendered into the policy, not a
separate committed file. The policy is already read at the base and already
in the authority set, so pinning needs no new managed file and no new trust
rule, and a project's keys travel with its recorded selection. The gate
writes the file `ssh-keygen` reads from those keys, each bound to the one
namespace.

**2026-12-08: no pinned key refuses, with no first-use exception.** Admitting
the pull request that pins the first key by the key it pins would let
whoever opens that pull request choose the owner. The first key arrives in
the adoption instead, which revision 36 judges.

**2026-12-08: the carrier is a comment, verified, never attributed.** A
comment needs no push, so it leaves the signed head unchanged, and the owner
can post it before approving the Environment so that `ci-gate` runs once. A
signature in the pull request's body would become part of the squash commit
message. The comment's author is not read because the token that posts as
the owner is the thing an agent session may hold.

**2026-12-08: SSH signatures.** The repository had no signing check of its
own to reuse here: commit signing is GitHub's verification, and the offline
issuer's Ed25519 signatures (spec 035) authorize issuers and have their own
domains. `ssh-keygen -Y` is on every hosted runner, has namespaces, verifies
against an allowed-signers file as the owner's decision names, and admits
hardware-backed keys.

**2026-12-08: the number comes from `GITHUB_REF`.** The runner sets it, so
no workflow template changes and revision 37 is one script.

## Verification

Each line is one command. The tests make their own throwaway keys with
`ssh-keygen` and need it on `PATH`.

```verify:cli
cargo test -p statecraft-home --locked --lib setup::tests::owner_signers_are_bare_public_keys
cargo test -p statecraft-home --locked --test setup_workflows an_approved_owner_exception_needs_the_owners_signature_over_the_head
cargo test -p statecraft-home --locked --test setup_workflows a_base_that_pins_no_owner_signer_admits_no_owner_exception
cargo test -p statecraft-home --locked --test setup_workflows a_pull_request_that_needs_no_owner_exception_is_read_for_no_signature
cargo test -p statecraft-home --locked --test setup_workflows a_queue_entry_whose_exception_was_approved_is_verified_again
cargo test -p statecraft-home --locked --test setup_workflows inverting_a_blocking_branch_of_ci_gate_is_noticed
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_thirty_six_project_upgrades_to_revision_thirty_seven
```
