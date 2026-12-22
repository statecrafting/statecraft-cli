---
id: "185-release-id-and-kill-mode"
title: "The update manifest's release is the platform's RevisionId, and the Linux unit stops the worker with KillMode=mixed"
status: draft
implementation: pending
created: "2026-12-22"
summary: >
  Amends spec 175 in two places; nothing here is decided. The manifest's
  release names the tagged commit today, but a host.update approval names a
  RevisionId, so a manifest carrying a commit id is staged and can never be
  approved. This draft makes release the RevisionId, refuses any other form
  in the worker, and has one principal register the commit first: a person
  until the platform enrols a runner, then a release-only runner. The
  systemd unit keeps the control-group kill mode, which on a stop signals
  the act that spec 176 lets finish. This draft states KillMode=mixed and a
  stop timeout longer than spec 176's bound.
amends:
  - "121-host-mode-and-hub-login"
  - "175-distribution-and-host-service"
depends_on:
  - "121-host-mode-and-hub-login"
  - "175-distribution-and-host-service"
  - "176-host-run-stops-on-request"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The update manifest's release is the RevisionId the platform returned for the tagged commit, 64 lowercase hexadecimal characters; the worker refuses a manifest whose release has any other form with the word channel, downloads no archive for it and stages nothing."
    anchor: "3-1-the-manifest-s-release"
  - id: "R-2"
    kind: requirement
    text: "Exactly one principal registers a release's tagged commit, before the manifest is written and signed, and only that principal repeats the request, with the same body: a person holding submitter, who puts the id the cell answered in the signed tag's message, or, once the platform enrols one, a release-only runner the job acts as when the tag carries no id. The job never computes an id, and refuses a malformed or repeated one; with no id it writes no manifest and publishes no bundle set. A dry run registers nothing."
    anchor: "3-2-one-principal-registers-first"
  - id: "R-3"
    kind: requirement
    text: "The systemd user unit states KillMode=mixed and TimeoutStopSec=30, so a stop signals the worker alone, and what is left is killed when the worker has exited or 30 seconds have passed."
    anchor: "3-3-the-unit-s-stop"
  - id: "V-1"
    kind: verification
    text: "A manifest whose release is a 40-character commit id, 64 uppercase hexadecimal characters or 63 lowercase ones is refused channel with no archive fetched, and one with 64 lowercase characters is staged; against a fake cell, a tag carrying one well-formed id gives a manifest with that id and no registration request, a tag carrying a malformed id or two ids is refused before signing, a tag carrying none gives the id the cell answered the runner, the same on a repeat, and with no runner gives no manifest; the rendered unit holds KillMode=mixed and TimeoutStopSec=30; and under a systemd user manager, systemctl --user stop during an act lets the act end and the worker exit 0 with stopped requested."
    anchor: "verification"
    inputs:
      - "crates/statecraft-host/src/update.rs"
      - "crates/statecraft-host/tests/update.rs"
      - "specs/175-distribution-and-host-service/spec.md"
      - "specs/176-host-run-stops-on-request/spec.md"
---

# 185: The manifest's release id and the unit's kill mode

## 1. Purpose

Two sentences of spec 175 do not work with what they meet.

**`release`.** Section 3.2 has it "naming the tagged commit". Spec 121
section 3.8 rule 3 approves `{ release: RevisionId, version, hosts }`, and
rule 4 refuses `release-mismatch` unless the two are equal. The platform's
`RevisionId` is the hash of the fact that registers a revision: repository,
commit, tree, base and who registered it (platform spec 005 B-1). It is not
the commit id and cannot be worked out from the commit alone. The worker
today takes any 1 to 128 printable characters (`release_valid`), so it would
stage a commit id. The phone reads only 64 lowercase hexadecimal characters,
so nobody could approve it.

**The kill mode.** Section 3.4 gives the unit "the default control-group
kill mode". Spec 176 section 3.2 lets the act in flight run to its end after
the first stop signal. That mode sends the signal to the act as well.

## 2. Territory

This spec establishes no file. The implementing changes edit
`crates/statecraft-host/` (spec 121), and declare the `extends` edge then.
The release workflow is an authority file (spec 175 section 2): its change
is the owner's, on its own.

## 3. Behavior

Written to the recommendations of section 6, none of which is decided.

### 3.1 The manifest's release

`release` in `latest.json` is the `RevisionId` the platform returned for the
tagged commit: 64 characters, each `0` to `9` or `a` to `f`. The worker
refuses any other form with its existing word for a bad manifest, `channel`,
before it downloads an archive. The other members are unchanged.

### 3.2 One principal registers first

The id comes from the cell's answer to `POST
/api/repositories/{id}/revisions` for the tagged commit, never from a
computation here. Exactly one principal registers a given release, and only
that principal repeats the request:

- **A person, until the platform enrols a runner.** Someone holding
  `submitter` on this repository registers the commit from their own `hosted
  login`, before tagging. They put the id in the signed tag's message as one
  line, `Release-Revision: <id>`. The job registers nothing.
- **A release-only runner, after that.** When the tag carries no such line,
  the job registers the commit as the runner and takes the id it is answered.

The request is the one `hosted submit` sends: the commit, its tree and the
base its receipt names, if any. The same principal then submits the evidence.
An identical request by the same principal answers `200` and the first id;
another tree, base or registrant answers `201` and a second id, which has
none of the first one's evidence.

**What the job can check.** The form, and that there is one line. It cannot
confirm a person's id. No route finds a revision by commit. The decision
route returns an id's registration, commit included, but needs a login the
job does not hold, and platform spec 026 B-2 does not list it for a runner.
The person can read it there before tagging. Otherwise a wrong id is found
only at approval, and not even there when it names another admitted revision
of the tenant.

With no id, the job writes no manifest and publishes no bundle set; spec
057's set is unaffected. A dry run registers nothing and reads no id: its
manifest carries 64 zeros and is never published.

Registration is not admission. The platform accepts an approval only for an
admitted revision of a repository of the tenant (platform spec 009 H-11), so
the release commit also needs its evidence and a reviewer's decision before
the approval, though not before the release.

**The first release.** There is no circle. The first bundle is installed by
hand (spec 175 section 3.5), so it needs no approval, and registering needs
the cell and no host. A host must run some bundle to stage the next one, never
the one being approved. The repository itself must be registered once, by an
admin, before the first manifest. The id covers the commit, so it cannot be
committed; it does not cover the tag, so the tag's message can carry it.

### 3.3 The unit's stop

The unit of spec 175 section 3.4 states `KillMode=mixed` and
`TimeoutStopSec=30` in place of the default kill mode. As systemd documents
`mixed` (systemd.kill(5), read 2026-12-22 for systemd 263,
`https://www.freedesktop.org/software/systemd/man/latest/systemd.kill.html`),
"the SIGTERM signal (see below) is sent to the main process while the
subsequent SIGKILL signal (see below) is sent to all remaining processes of
the unit's control group". `SIGKILL` follows when the main process has exited
or `TimeoutStopSec` has passed, whichever is first.

So the worker alone hears the stop, finishes the act, and exits. Spec 176's
10 second bound and the reaping of a forced child fit inside 30 seconds. The
timeout is stated because its default, 90 seconds, is the user manager's
`DefaultTimeoutStopSec`, which an administrator can set below the bound.

Spec 121 section 3.4 rule 4 says each child receives the interruption its
verb handles when the worker exits. That holds for a stop, where the worker
signals its child itself. When the worker crashes under this unit, what it
leaves is killed without that interruption and goes to reconciliation.

## 4. Out of scope

- The macOS agent: launchd's stop keys are unchanged.
- The platform's second id for one commit, and its admission rules.
- The shape of the host state's `update` member as the phone reads it.

## 5. Resolved decisions

None. Every choice here is a recommendation in section 6.

## 6. Open for the owner

1. **What `release` carries.**
   (a) The `RevisionId`, from the cell's answer (sections 3.1 and 3.2).
   (b) The `RevisionId` and a `commit` member beside it: a person can read
   which commit it is, but it costs all that (a) costs, and the worker cannot
   check that the two agree.
   (c) The commit, which the cell maps to a revision: a release needs no cell
   and no credential, but the platform's act, approval record and phone card
   change, one commit may have two revisions, and the host trusts the cell's
   mapping.
   (d) The `RevisionId` computed by the job without the cell and registered
   later: this repository then copies the platform's encoding, and an id
   whose registration differs in any field can never be approved.
   Recommendation: (a).
   Consequence: no release can be registered while the cell is down, so none
   without an id gets a manifest; someone must hold a credential that may
   register (item 2); and a published release stays unapprovable until its
   revision is admitted.

2. **Who registers the release.**
   (a) A person holding `submitter`, from their own `hosted login`, until the
   platform enrols a runner; a release-only `runner` holding `submitter` on
   this repository alone, its secret in the `release` environment, after
   that. The change needs no amendment.
   (b) A runner only. None can be enrolled today: platform spec 026's P-4,
   P-5 and P-9 are open, with no date, so no bundle set would be published
   until they are met.
   (c) A person's login kept as a release secret: the job then holds every
   role that person holds.
   Recommendation: (a).
   Consequence: while a person registers, each release has a manual step, the
   job cannot confirm the id (section 3.2), and the tagged commit needs a
   local acceptance receipt.
   In a repository with one owner there is a further cost. Registering makes
   that person the submitter. A policy with `approver_may_not_be_submitter`
   then refuses their own approval (`approver-is-submitter`), the revision is
   never admitted, H-11 is never met, and no host can be updated from the
   phone. It takes a second person to register or to approve, a policy
   without that rule, or the runner.
   Which policy would judge this repository is not known: this repository
   names no cell, and the platform's records show no registration of it. The
   platform reports that none of this has been tried on the live cell.

3. **How the unit stops the worker.**
   (a) `KillMode=mixed` with `TimeoutStopSec=30`.
   (b) Keep `control-group`: a crashed worker's children still get `SIGTERM`
   first, but every stop interrupts the act, so spec 176 R-2 fails on Linux.
   (c) `KillMode=process`: systemd marks it "not recommended", since children
   may outlive the service.
   Recommendation: (a).
   Consequence: a process the worker leaves behind, after a stop or a crash,
   is killed with no chance to clean up, and a stuck stop takes up to 30
   seconds.

## Verification

No command is declared until the implementing changes write the tests V-1
names. Its last clause needs a Linux host with a systemd user manager.
