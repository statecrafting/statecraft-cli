---
id: "141-owner-signers-required"
title: "Setup profile revision 41: owner signers are a prerequisite, doctor names an exception that fails open, and a signer may require user verification"
status: approved
implementation: in-progress
created: "2026-12-10"
summary: >
  Amends specs 012 and 119. The owner exception is an Environment approval,
  and on a private repository below GitHub Enterprise the Environment can
  ask no one, so the exception passes by itself (issue #440). Spec 119's
  signature closes that where governance.owner_signers is pinned, and a
  project that pins none admits no owner act at all. Revision 41 makes the
  signers a prerequisite: without them the profile is withheld, with a
  message naming the parameter and the line to add. doctor --remote reports,
  as a finding, an exception Environment that asks no reviewer or lets the
  author approve, whenever the policy pins no signer. And a signer may be
  marked verify-required. The gate reads a security-key signature's flags
  itself, because OpenSSH checks neither: it requires user presence of every
  security-key signature, and user verification of a marked signer's.
amends:
  - "012-remote-desired-state"
  - "119-signed-owner-exception"
extends:
  # The revision and its obligation line, the prerequisite, the signer
  # shape, doctor's ownerAct field, ci-gate.sh's flag check, and the tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The command-surface tests whose fixtures apply the registered profile:
  # they declare a signer, because a plan without one is now withheld.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "012-remote-desired-state"
  - "018-governed-bootstrap-inputs"
  - "119-signed-owner-exception"
obligations:
  - id: "R-1"
    kind: requirement
    text: "doctor --remote reports reviewException.ownerAct: drifted, a finding, when the recorded policy pins no governance.owner_signers and the exception Environment is absent, has no required_reviewers rule, has one naming no reviewer, or has prevent_self_review false, whatever the repository's plan; matching when the policy pins a signer; unavailable or unauthorized when the Environment cannot be read; the existing reviewException fields are unchanged."
    anchor: "3-1-doctor-names-an-exception-that-fails-open"
  - id: "R-2"
    kind: requirement
    text: "From revision 41 governance.owner_signers is a prerequisite of the profile: a plan whose effective parameters pin no signer is withheld whole, and the prerequisite's remedy names the parameter, the block to add it to and a line of the accepted shape."
    anchor: "3-2-owner-signers-are-a-prerequisite"
  - id: "R-3"
    kind: requirement
    text: "An owner_signers entry is a bare key as spec 119 section 3.1 admits, or exactly verify-required, one space and such a key whose type is sk-ssh-ed25519@openssh.com or sk-ecdsa-sha2-nistp256@openssh.com; no other option, spacing or key type is admitted; the prefix is rendered into the policy as part of the entry."
    anchor: "3-3-a-signer-that-requires-user-verification"
  - id: "R-4"
    kind: requirement
    text: "The gate writes each entry's allowed-signers line without the prefix, as spec 119 does; after ssh-keygen verifies a signature by a security-key type, the gate reads the flags byte of the signature field of the SSHSIG blob and admits the signature only when its user-present bit (0x01) is set and, for a key marked verify-required, also its user-verified bit (0x04); a blob it cannot parse to that byte admits nothing."
    anchor: "3-3-a-signer-that-requires-user-verification"
  - id: "R-5"
    kind: requirement
    text: "Every plan carries a revision 41 line among its obligations; a revision 40 project that pins a signer upgrades in one ordinary plan in which ci-gate.sh and the CI workflow are the only templates that change beyond the revision and identity they name; no required remote check and no branch-protection authority changes."
    anchor: "3-4-the-revision-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "doctor --remote, against a recorded host, reports ownerAct drifted for an absent Environment, one with no reviewers rule and one with self-review allowed when no signer is pinned, matching when one is, and unavailable on a failed read; a revision 41 plan with no signer is withheld naming the parameter and a line; each malformed prefixed entry refuses, as does a key pinned once bare and once with the prefix; with throwaway security-key signatures made in the test, a verify-required signer's signature with UP and UV set is admitted and one with either clear, or truncated before the flags, is refused; an unmarked security-key signer's signature is admitted with UP set whatever UV is, and refused with UP clear; a signature by a key that is not a security key is judged as spec 119 judges it; a revision 40 project upgrades."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/src/remote_state.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
---

# 141: Setup profile revision 41: owner signers are a prerequisite, doctor names an exception that fails open, and a signer may require user verification

## 1. Purpose

Issue #440: the `review-exception` job waits on the
`statecraft-review-exception` Environment, and on a private repository
below GitHub Enterprise the Environment cannot have required reviewers
(spec 012 section 3.5). The job then succeeds in seconds with no approver,
and `ci-gate` admits an authority change or a review with findings on the
AI's word.

Spec 119 (revision 37) closed this where it is used: an approved exception
also needs the owner's SSH signature over the exact head, by a key the
policy at the base pins. Two gaps remain. A project that pins no key gets a
profile it cannot pass an owner act through, and nothing says so before the
first such pull request. And `doctor` reports an unprotected Environment
only as a field that does not match a declared reviewer, never as the gate
failing open.

A third gap was measured on 2026-12-10. statecrafting/statecraft-host
PR #1 (`scripts/p0-passkey-sshsig.py`) found that `ssh-keygen -Y verify`
does not check a security key's user-verification flag, so a phone passkey
pinned as an owner signer admits a signature made with a tap and no Face
ID. statecrafting/statecraft-host PR #2 then found that, with an
allowed-signers line carrying no option, OpenSSH 10.2p1 also accepts a
webauthn security-key assertion with the user-presence flag clear, and with
both flags clear. The gate therefore cannot rely on OpenSSH for either
flag.

## 2. Territory

This spec establishes no file. It changes the `ci-gate.sh` template under
`crates/statecraft-home/profiles/github-actions-rust/scripts/`, the
revision, its obligation line, the prerequisite and the signer shape in
`crates/statecraft-home/src/setup.rs` and `prerequisite.rs`, the remote
comparison in `crates/statecraft-home/src/remote_state.rs`, and the tests
under `crates/statecraft-home/tests/`. The implementing change declares its
additive `extends` edge on `crates/statecraft-home/`; a draft declares none.

Precondition: issue #661, a withheld profile keeping the ignore fragment it
previously wrote, is fixed first. This revision makes withholding the
outcome for every project that pins no signer, so a withheld plan must not
drop `.bin/` from `.gitignore`.

## 3. Behavior

### 3.1 doctor names an exception that fails open

`doctor --remote` gains one field, `reviewException.ownerAct`, beside the
existing `reviewException.environment`, `.reviewers` and
`.preventSelfReview` of spec 012 section 3.3 rule 5, which are unchanged. It
reads `parameters.ownerSigners` from the policy the repository records and
the Environment the existing fields already read:

| Policy pins a signer | Environment | State |
|---|---|---|
| yes | any | `matching`: spec 119's signature is required whatever the Environment asks. |
| no | absent | `drifted` |
| no | no `required_reviewers` rule | `drifted` |
| no | a rule with `prevent_self_review` false | `drifted` |
| no | a rule naming no reviewer | `drifted` |
| no | a rule with a reviewer and `prevent_self_review` true | `matching` |
| no | cannot be read | `unavailable` or `unauthorized`, as the existing fields report it |

A `drifted` reason says that the owner exception fails open and names the
remedy: pin `governance.owner_signers`. It is `drifted` on every plan,
including one on which required reviewers are `unsupported`: the remedy is
available on every plan, and the state is about the gate, not the
Environment. Under spec 012 section 3.2 a field that is not `matching` makes
`doctor --remote` exit with a finding.

### 3.2 Owner signers are a prerequisite

From revision 41 the profile has one more prerequisite, owned by the
project: `governance.owner_signers` among the effective parameters. It is
met when the parameter pins at least one entry of section 3.3's shape, and
observed from the parameters, never from the candidate's policy. Unmet, the
whole profile is withheld, as for `deny.toml` (spec 044):

```text
setup      prerequisite governance.owner_signers: UNMET (absent; owner target project)
             the whole profile is withheld; revision 41 admits an owner act only with the owner's signature: add to the project.setup block of .statecraft/environment.json (or the setup input) a line such as
             "governance.owner_signers": ["ssh-ed25519 AAAAC3Nza..."]
             with the public key printed by ssh-keygen -y -f <your signing key>, without its comment
```

### 3.3 A signer that requires user verification

An entry of `governance.owner_signers` is either a bare key as spec 119
section 3.1 admits, or exactly:

```text
verify-required sk-ssh-ed25519@openssh.com AAAA...
verify-required sk-ecdsa-sha2-nistp256@openssh.com AAAA...
```

The prefix is the one word `verify-required` and one space, and it is
admitted only before one of the two security-key types. Any other option,
another spacing, the prefix on another key type, or the prefix twice refuses
the plan. The entry, prefix included, is rendered into the policy, so adding
or removing it is an authority change judged by the base. A key pinned once
with and once without the prefix is a repeated key and refuses.

The gate writes each entry's allowed-signers line without the prefix, as
`owner namespaces="statecraft-reserved-act" <key>`, unchanged from spec 119.
OpenSSH does not accept `verify-required` on an allowed-signers line (section
5), and OpenSSH does not enforce user presence on a webauthn signature
either (section 1), so the gate checks the flags itself. When
`ssh-keygen -Y verify` admits a signature by a key of a security-key type
(`sk-ssh-ed25519@openssh.com` or `sk-ecdsa-sha2-nistp256@openssh.com`,
identified by comparing the reported fingerprint with the pinned keys'
fingerprints), the gate decodes the armored
blob and reads, in order: the six bytes `SSHSIG`, a 32-bit version, then
the public key, namespace, reserved and hash-algorithm strings (each a
32-bit length and its bytes), then the signature string; inside that, the
signature-type string and the signature string, and then one byte, the
flags. The signature is admitted only when the flags have bit `0x01`
(user present) set and, for a key marked `verify-required`, also bit `0x04`
(user verified). A blob that ends before that byte, or whose lengths run
past its end, admits nothing, and the gate says which. A key that is not of
a security-key type has no flags and is judged as spec 119 judges it.

### 3.4 The revision and the upgrade

The profile becomes revision 41 with a new identity, and every plan carries
an obligation line for it. A revision 40 project that pins a signer
upgrades in one ordinary plan in which `ci-gate.sh` (the flag check) and the
CI workflow (its revision and identity) are the only templates that change;
a second plan writes nothing. A project that pins none is withheld at
revision 41 until it does. No required remote check and no branch-protection
authority changes.

## 4. Out of scope

- A second exception mechanism (issue #440's `code-owner-review`). With a
  signer pinned the Environment is no longer the only party to the owner act.
- Failing the `review-exception` job on an unprotected Environment (issue
  #440 item 1); the signature does that work at `ci-gate`.
- Verifying user verification on a key that is not a security key, which
  has no such flag.
- SSH certificates and their critical options.

## 5. Resolved decisions

**2026-12-10 (owner's decisions): the remainder of issue #440.** `doctor`
reports, as a finding, an exception Environment without a required-reviewers
rule, or with self-review allowed, when the policy pins no owner signer;
from revision 41 a declared `governance.owner_signers` is a prerequisite,
withheld with a message naming the parameter and the line to add, the
`deny.toml` pattern; and an owner signer may require user verification,
marked by exactly the word `verify-required` before the key and nothing
else, amending spec 119 section 3.1's "no option". The owner confirmed the
recommendations in session on 2026-12-10. Issue #661 is a precondition.

**2026-12-10: the gate reads the flag, because OpenSSH will not.** The
decision above expected the mark to be rendered into the allowed-signers
line as `owner namespaces="statecraft-reserved-act",verify-required <key>`.
Measured on 2026-12-10 with OpenSSH 10.2p1 (macOS), a line carrying
`verify-required` in either position is refused, `bad options: unknown key
option`, and nothing verifies. OpenSSH's `sshsig.c` parses only
`cert-authority`, `namespaces`, `valid-after` and `valid-before` on an
allowed-signers line; it honours `verify-required` only as a critical option
of a certificate, a check added upstream on 2026-11-25. This draft keeps the
decided parameter shape and moves the check into the gate. Section 6 item 1
asks the owner to confirm the change.

**2026-12-10: user presence is checked for every security key.**
statecrafting/statecraft-host PR #2 measured OpenSSH 10.2p1 accepting a
webauthn assertion with user presence clear, and with presence and
verification both clear, from a line with no option, so `verify-required`
alone would cover verification only. The host-side check of statecraft-host
step 6 is not the gate: a signature made elsewhere reaches the gate without
it. This draft therefore has the gate require the presence bit of every
security-key signature, and the verification bit of a marked one. OpenSSH
10.2p1 is also what GitHub's `ubuntu-latest` (Ubuntu 26) runs; 9.6p1 is
`ubuntu-24.04`. Section 6 item 2 asks the owner to confirm.

**2026-12-10 (owner's decision): the gate reads the signature's flags.**
Former section 6 item 1. The owner took the recommendation: the gate reads
the flags byte itself (section 3.3), which works with every OpenSSH that
verifies SSHSIG today. An owner certificate would wait on an OpenSSH release
with the 2026-11-25 check on every runner and add a CA to the trust root.

**2026-12-10 (owner's decision): user presence is required of every
security-key signature, and no key is marked.** Former section 6 item 2. The
owner decided for section 3.3 as drafted: the gate requires bit `0x01` of
every security-key signature and bit `0x04` only of a key marked
`verify-required`. Verification is not required of every key: the owner's
Mac key signs with flags `0x21`, presence without verification, and would be
refused. Every key, the phone key included, is approved by a touch or Face
ID and is pinned bare; the mark stays as a per-key option that no key uses.

**2026-12-11: choices of the implementation.** The design was silent on
each; none changes a requirement.

- `reviewException.ownerAct` reads `parameters.ownerSigners` from the policy
  on the default branch, through the host: the policy the gate judges by, and
  the one the `profile` field already reads, so no read is added. A policy
  absent there, or not JSON, pins no signer. A policy that cannot be read
  gives the field the state of that failed read, as an Environment that
  cannot be read does. An Environment read the host calls unsupported is
  `drifted`, under section 3.1's "on every plan". With no host to ask, the
  field is `unverified` like every other.
- The CI workflow template is unchanged: it names its revision and identity
  and nothing else of it moves. `ci-gate.sh` is the one template whose body
  changes, and revision 41 only adds lines to it.
- The prerequisite is observed as `absent` or `<n> pinned`. Its remedy is the
  three lines of section 3.2, and a plan prints each line of an unmet
  prerequisite's consequence on its own indented line.
- The gate finds the key that signed by comparing the fingerprint
  `ssh-keygen -Y verify` reports with `ssh-keygen -l` of each pinned key. A
  verified signature whose key it cannot find that way is not admitted. A
  signature refused for its flags does not end the search: older signatures
  are still tried, and when none is admitted the gate reports the newest
  refusal. The blob is decoded with `base64` and read with `od`.
- A policy at the base that marks `verify-required` a key that is not a
  security key, which no revision 41 plan renders, admits nothing.
- The tests' software authenticator is an Ed25519 key behind the `ring`
  provider this crate already links through `rustls`, signing as
  `sk-ssh-ed25519@openssh.com`; no dependency is added. The ECDSA
  security-key type shares the blob layout the gate reads and has no
  signature test of its own. `ssh-keygen` itself refuses a blob that ends
  before the flags, so the gate's own refusal of one is tested under an
  `ssh-keygen` stub that admits it.
- A test fixture that plans revision 41 pins a fixture key, because a plan
  without one is now withheld. That reaches two test files of
  `crates/statecraft-cli/`, hence the second `extends` edge; no verb of the
  product changes.

## 6. Open for the owner

1. **Where user verification is checked.** Closed by the owner on 2026-12-10
   (section 5): the gate reads the signature's flags byte itself. Kept as a
   numbered entry so later references stay stable.
2. **Which flags the gate requires.** Closed by the owner on 2026-12-10
   (section 5): user presence of every security-key signature, user
   verification only of a key marked `verify-required`, and no key is
   marked. Kept as a numbered entry so later references stay stable.

## Verification

Each line is one command; the tests are written by the implementation. The
flag tests build their security-key signatures in the test with a software
authenticator, as the measurement script does, and need `ssh-keygen` on
`PATH`.

```verify:cli
cargo test -p statecraft-home --locked --test remote_desired_state the_owner_act_fails_open_
cargo test -p statecraft-home --locked --test setup_workflows owner_signers_prerequisite_
cargo test -p statecraft-home --locked --test setup_workflows a_verify_required_signer_
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_project_upgrades_to_revision_forty_one
```
