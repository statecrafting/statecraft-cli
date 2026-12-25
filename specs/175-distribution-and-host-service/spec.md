---
id: "175-distribution-and-host-service"
title: "statecraft-cli reaches a machine as attested archives or a signed, notarized macOS bundle, and its host worker runs after a reboot only as a service its person registered"
status: approved
implementation: pending
created: "2026-12-19"
summary: >
  The distribution spec spec 121 section 3.11 names as "032" and founding
  row AG names as 032-distribution-and-release. It states as a contract what
  spec 057's release workflow already publishes, and adds a macOS app bundle
  signed under a Developer ID, notarized and stapled, with the update
  archive and signed manifest spec 121 section 3.8 reads. It gives the
  install, update and uninstall path per platform, and one verb group,
  host service, that registers host run as the person's macOS login item or
  Linux systemd user unit only after that person confirms it at a terminal.
  An update applied under a registered service is restarted by the service
  manager from the same path. Signing identities, the Apple team, the
  notarization credential and the updater key are the owner's inputs.
amends:
  - "006-command-surface"
  - "121-host-mode-and-hub-login"
# "crates/statecraft-host/Cargo.toml" takes plist, for section 3.6's
# comparison, at the version the verifier's crate already locks; "Cargo.lock"
# gains that edge and no package. "spec-spine.toml" hashes packaging/, whose
# files the implementing change adds and claims.
establishes:
  - "packaging/macos/Info.plist"
  - "packaging/macos/entitlements.plist"
  - "packaging/macos/ing.statecraft.app.worker.plist"
extends:
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "039-local-cockpit-authority"
  - "057-release-delivery"
  - "121-host-mode-and-hub-login"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A release publishes spec 057's set unchanged and, from the same tagged commit, a universal Statecraft.app as a signed, notarized and stapled disk image, the update archive of the stapled app with its updater signature, and an update manifest signed by the same key; each new asset carries a build-provenance attestation, and nothing publishes unless the hosts' own verifier accepts the update archive with the real team and the committed public key."
    anchor: "3-1-release-artifacts"
  - id: "R-2"
    kind: requirement
    text: "Signing material reaches one job only, in a protected environment the owner approves for each run, after every build step; the bundle and every executable in it carry the hardened runtime, a secure timestamp and no entitlement that a measured failure has not required."
    anchor: "3-3-the-macos-bundle"
  - id: "R-3"
    kind: requirement
    text: "host service enable registers host run for the invoking user only, as a login item from the bundle on macOS or a systemd user unit on Linux, and only after the person types the confirmation at a terminal; it refuses without a terminal, inside a run attempt, as root, before host login, and on macOS outside the installed bundle; no relayed act, flag or file skips the confirmation."
    anchor: "3-4-the-host-service"
  - id: "R-4"
    kind: requirement
    text: "The registered service runs host run with no argument, variable or file beyond a terminal start; host service status reports the registration as the service manager sees it, and host service disable removes it without stopping any run other than through the worker's own exit."
    anchor: "3-4-the-host-service"
  - id: "R-5"
    kind: requirement
    text: "An update applied under a registered service keeps the bundle path, identifiers and team, refuses service-changed when the staged bundle's agent label or program differs from the installed one, and is restarted by the service manager from the new bundle; nothing in distribution changes the host's issuer-root pin, credential, enrolment or the run sandbox."
    anchor: "3-6-updates-against-a-running-service"
  - id: "V-1"
    kind: verification
    text: "A dry run publishes nothing and produces the bundle, disk image, update archive and manifest that the verifier accepts; host service enable refuses each listed precondition with its word and, confirmed, writes a registration that status reports and disable removes; an update apply under a service with a changed agent refuses service-changed and leaves the installed bundle in place."
    anchor: "verification"
    inputs:
      - "specs/057-release-delivery/spec.md"
      - "specs/121-host-mode-and-hub-login/spec.md"
---

# 175: Distribution and the host service

## 1. Purpose

Today `statecraft-cli` reaches a machine only through spec 057's release:
four cargo-dist archives, a shell installer and a Homebrew formula. Spec
121's host mode needs two things that release does not give it: a macOS
application bundle that its signed update (section 3.8) can verify and
replace, and a way for `host run` to start again after a reboot. Spec 121
section 3.11 lists "the macOS bundle, login item and signed release
workflow in this repository" as a surface that does not exist and names
its owner as "the distribution spec ... `032-distribution-and-release`",
founding row AG. **This is that spec.** The number 032 in this corpus is a
different spec, and spec 121's reference is corrected to this one at
ratification (section 6 item 9).

Spec 039 section 3.3 requires the distribution spec to define exact-byte
signatures, rooted trust, rollback refusal, verified staging, atomic
activation and the zero-network offline path. Section 3.7 maps each to the
rule that meets it.

## 2. Territory

No file is claimed. The release workflow and the root `Cargo.toml` are
unclaimed authority files (spec 057 section 2, O-4): each changes only by
its own change, decided by the owner. The implementing changes declare:

- `crates/statecraft-cli/` (spec 006): the `host service` verb group;
- `crates/statecraft-host/` (spec 121): registration, status and removal,
  and the `service-changed` check of section 3.6;
- `packaging/macos/`: the bundle's `Info.plist`, the agent property list
  and the entitlements file, claimed in this spec's `establishes` by the
  change that writes them;
- `scripts/release/`: the bundle, signing, notarization and manifest
  scripts, under the `scripts/**` rule spec 057 already uses.

The prototype seat (`statecrafting/statecraft-seat`, its `docs/release.md`,
`docs/host-setup.md` and `src-tauri/launchd/`) is prior art. Nothing is
copied from it; where this spec differs, section 5 says why.

## 3. Behavior

### 3.1 Release artifacts

What a release publishes is the consumer's contract. How it is made, what
starts it and what is refused before a build are spec 057's and its
workflow's, cited and not restated.

**Spec 057's set, as published.** The `v0.2.0` run (workflow run
50545002334, 2026-12-19, success) published 19 assets: for each of
`aarch64-apple-darwin`, `x86_64-apple-darwin`, `aarch64-unknown-linux-gnu`
and `x86_64-unknown-linux-gnu`, the archive `statecraft-cli-<target>.tar.xz`
with its `.sha256` sidecar, its keyless build-provenance attestation as
`.intoto.jsonl` and its CycloneDX SBOM as `.cdx.json`; and once, the
hardened `statecraft-cli-installer.sh` with its `.sha256` and the formula
`statecraft-cli.rb`. A consumer verifies an archive offline by its sidecar
and, with the network, by `gh attestation verify <archive> --repo
statecrafting/statecraft-cli`. This spec changes none of it.

**The bundle set, added.** From the same tagged commit:

| Asset | What |
|---|---|
| `Statecraft-<version>-universal.dmg` | the disk image holding `Statecraft.app`, signed, notarized and stapled |
| `Statecraft.app.tar.gz` | the update archive: the stapled app, packed after stapling |
| `Statecraft.app.tar.gz.sig` | the updater signature over the archive's exact bytes |
| `latest.json` | the update manifest of section 3.2 |
| `latest.json.sig` | the updater signature over the manifest's exact bytes |

Each carries a `.sha256` sidecar and a build-provenance attestation as
spec 057 section 3.4 gives the archives. Before anything publishes, the
workflow runs `statecraft-update-verify`, the code every host runs, on the
update archive with the real team, the committed public key and running
version `0.0.0`; a refusal stops the release. A dry-run tag runs the same
jobs, signing included, and publishes nothing, as spec 057's dry run does.

### 3.2 The update manifest

`latest.json` is `statecraft-cli/update-manifest/v1`:

| Member | Meaning |
|---|---|
| `version` | the bundle's version, the workspace version of the tag |
| `release` | the release revision spec 121 section 3.8 rule 4 compares, naming the tagged commit |
| `archive` | `Statecraft.app.tar.gz` |
| `sha256` | the archive's SHA-256 |

Its address is the `latest` release download of this public repository,
compiled in as spec 121 section 3.8 rule 1 requires. The worker verifies
`latest.json.sig` under the compiled-in updater key before it reads any
member, and refuses a manifest whose `sha256` differs from the downloaded
archive's. These two checks come before spec 121 section 3.8 rule 2's
order, which is unchanged.

### 3.3 The macOS bundle

`Statecraft.app`, universal (`arm64` and `x86_64`), macOS 13 or later:

| Path in the bundle | What | Signed as |
|---|---|---|
| `Contents/MacOS/statecraft-cli` | this binary, the main executable | the bundle identifier |
| `Contents/MacOS/statecraft-host-worker` | the same build, the path `statecraft-update-verify` checks | the worker identifier |
| `Contents/Library/LaunchAgents/<worker identifier>.plist` | the agent of section 3.4 | (sealed in the bundle) |
| `Contents/Info.plist` | version, identifiers, `LSUIElement` true | (sealed in the bundle) |

Opening the bundle shows no window and registers nothing (section 6 item
7). The person runs the CLI from the bundle, or links it into their own
`PATH`; installing the bundle writes nothing outside it.

**Signing.** The workflow builds the bundle unsigned, then, in the one job
that holds the signing material: imports the Developer ID Application
identity into a keychain made for the job; signs the worker under the
worker identifier and then the bundle under the bundle identifier, each
with the hardened runtime, a secure timestamp and the committed
entitlements file, which starts empty and gains an entry only for a
measured failure, recorded in section 5; and checks that every executable
is signed by the expected team. The keychain and every key file are
removed whatever the job's outcome.

**Notarization.** The app is submitted with the notarization credential of
section 6 item 2; any status but accepted fails the release. The ticket is
stapled to the app and validated, then the disk image is built, signed,
notarized and stapled the same way. The update archive is packed from the
stapled app and signed with the updater key.

**Custody.** The signing identity, the notarization credential and the
updater private key exist only as secrets of a protected `release`
environment that admits version tags only and that the owner approves for
each run. No job before that one names the environment, and none of the
material is kept on a machine afterwards. The updater public key is
committed and compiled in.

### 3.4 The host service

```
statecraft-cli host service enable
statecraft-cli host service status [--json]
statecraft-cli host service disable
```

**Enable** registers `host run` to start at the person's login and to be
restarted when it stops. It checks, in order, and refuses (exit 2) with
the word given:

| Must hold | Refusal otherwise |
|---|---|
| neither `STATECRAFT_RUN_ID` nor `STATECRAFT_ATTEMPT` is set (spec 063 section 3.9's test) | `inside-run-attempt` |
| the effective user is not root | `root-refused` |
| standard input and output are a terminal | `terminal-required` |
| `host login` has enrolled this host (spec 121 section 3.2) | `not-enrolled` |
| on macOS, it runs from the installed `Statecraft.app` | `not-installed-from-bundle` |

It then prints what it will register: the service manager, the label, the
program and arguments, that it starts at login and restarts on exit, where
the person sees it, and how to remove it. It registers only when the
person types `enable`; any other answer changes nothing. No flag, file,
variable or relayed act skips the prompt, and the verb is not in spec 121
section 3.6's closed table.

- **macOS.** The bundle's agent is registered through `SMAppService` for
  the invoking user, never as a daemon. macOS shows its own notification
  and lists Statecraft under System Settings, General, Login Items. When
  the system answers that approval is required, the verb says so and names
  that pane; it never works around a login item the person switched off.
- **Linux.** The verb writes `statecraft-host.service` under the user's
  `systemd` user directory, naming the canonical path of the running
  binary, then enables and starts it with `systemctl --user`. It never
  enables lingering: the unit starts at the person's login, and starting
  before login is the administrator's `loginctl enable-linger`, which
  `status` reports.

**The registered program.** The agent and the unit run the worker with the
arguments `host run` and the environment variable `LANG` only. They name
no hub, key, pin, profile, sandbox or path setting: a service worker reads
exactly what a terminal-started worker reads, and every attempt it starts
is under the same run sandbox. The agent sets `RunAtLoad`, `KeepAlive` and
a 10 second `ThrottleInterval`, and leaves `AbandonProcessGroup` unset, so
stopping the worker interrupts its children as spec 121 section 3.4 rule 4
requires. The unit sets `Restart=always`, `RestartSec=10`, no start limit
and the default control-group kill mode, to the same effect.

**One worker.** A terminal worker and a service worker contend for spec
121 section 3.4 rule 1's lock unchanged. A service worker that meets
`worker-running` exits, and the service manager starts it again after the
throttle interval, each time from the installed path.

**Status** reports `registered` (with `enabled`, `requires-approval` or
`disabled-by-user` on macOS, `enabled` or `disabled` on Linux), `running`
with the process id, `linger` on Linux, and the program path; or
`not-registered`. **Disable** unregisters the agent, or stops, disables and
deletes the unit and reloads the user manager. It is idempotent, needs no
enrolment and no prompt, and stops the worker only through the service
manager's stop, which the worker handles as any interruption.

### 3.5 Install, update and uninstall

| Platform and form | Install | Update | Uninstall |
|---|---|---|---|
| macOS or Linux, CLI | spec 057's shell installer into `CARGO_HOME`, the formula, or an archive by hand | run the installer or formula of the newer release; the CLI has no updater (`install-updater = false`) | delete the binary, or `brew uninstall` |
| macOS, host | open the disk image, move `Statecraft.app` to `/Applications`, run `host login`, then `host service enable` | spec 121 section 3.8, approved by the owner; a manual update is a newer disk image over a stopped service | `host service disable`, `host logout`, move the app to the Trash |
| Linux, host | the CLI as above, `host login`, then `host service enable` | as the CLI; the worker answers `not-installed-from-bundle` to an update | `host service disable`, `host logout`, delete the binary |

No verb deletes the product, the host directory or `~/.statecraft`;
removing them is the person's act, after the steps above. A bundle moved to
the Trash while still registered leaves an entry in Login Items that the
person removes there; `status` from any other installed copy reports it.

A bundle and a separately installed CLI are independent installs; the
service always runs the bundle's worker, and `--version` names each.

### 3.6 Updates against a running service

Spec 121 section 3.8 rule 4 swaps the bundle by two renames on one volume,
writes `updates/last.json`, answers `ok` and exits. Under a registered
service:

1. **Before the swap**, the worker refuses `service-changed` when the
   staged bundle's agent property list differs from the installed one in
   `Label`, `BundleProgram` or `ProgramArguments`. The registration names
   these; an update never changes what is registered.
2. **The swap keeps** the path `/Applications/Statecraft.app`, the bundle
   and worker identifiers and the team, so the registration stays valid
   and no prompt is needed.
3. **After the exit**, the service manager starts the worker again after
   the throttle interval, from the new bundle, and its first heartbeat
   reports the new version. A worker started in a terminal is not
   restarted; its last line tells the person to start it again.
4. **When the new worker does not come up**, the service keeps restarting
   it and the hub sees no heartbeat; going back is by hand from
   `updates/previous/` (spec 121 section 3.8 rule 4).
5. **What an update never touches**: the issuer-root pin, the credential,
   the enrolment, `directives.json` and the host key (spec 127). The
   archive holds the bundle and nothing else, and no step of an update
   runs code from it before the swap.

macOS may show its background-item notification again after a swap; that
is the system's, and the registration is unchanged.

### 3.7 Spec 039 section 3.3's requirements

| Requirement | Met by |
|---|---|
| exact-byte signatures | the updater signatures over the archive's and the manifest's bytes (sections 3.1, 3.2) |
| rooted trust | the compiled-in updater key and team, rooted as spec 121's 2026-12-09 decision records |
| rollback refusal | `statecraft-update-verify` refuses a version not strictly newer (spec 121 section 3.8 rule 2) |
| verified staging | staging only after the manifest, the archive and the code verify (section 3.2; spec 121 section 3.8 rule 2) |
| atomic activation | the two-rename swap, undone if the second fails (spec 121 section 3.8 rule 4) |
| zero-network offline path | an archive or disk image copied by hand installs offline: the sidecar, the updater signature and the stapled ticket verify without the network; attestations need it and are optional to install |

## 4. Out of scope

- How a release is started and admitted, the archives, SBOMs, installer
  and formula, and the Homebrew tap: spec 057.
- The approval, staging and swap of an update: spec 121 section 3.8.
- A windowed or tray application in the bundle (section 6 item 7).
- An updater for the CLI-only install, a Linux update channel, Windows.
- A LaunchDaemon, a system-wide unit, or any service for another user.
- Signing this product's records (`F-03`); see section 6 item 5.

## 5. Resolved decisions

**2026-12-19: drafted at the owner's request.** The owner asked on
2026-12-19 for the distribution spec, as spec 121's 2026-12-09 decision
said would be drafted next. Spec 121 is approved, so its reference to
"032" is left for ratification (section 6 item 9).

**2026-12-19: two copies of the binary in the bundle.** A bundle's
signature identifier is its main executable's, so one file cannot be
checked under both the bundle and the worker identifier, which
`statecraft-update-verify` requires and spec 121 moved intact. The worker
is therefore a second copy of the same build at the path that crate
names.

**2026-12-19: children are not abandoned.** The prototype's agent set
`AbandonProcessGroup` because its sessions belonged to `tmux`. Here a run
is owned by the worker's child (spec 121 section 3.4 rule 4), and an update
is refused while a run is live, so stopping the worker interrupts its
children.

**2026-12-19: a second worker exits rather than waits.** Waiting on the
lock would keep a process exec'd from a bundle an update may since have
replaced; exiting lets the service manager start a fresh one from the
installed path.

**2026-12-22 (owner's decision): the open items follow the recommendations,
the keys not named.** Items 2 and 4 to 9 are taken as recommended. Items 1 and
3 stay open: they name a signing identity and a key the owner has not named,
and until they do no bundle is signed and every host update is refused. Item
2 decides the credential's form; the credential itself is not yet named.
This entry records the owner's answers. It is not the ratification, which is
the owner's own signed act on the pull request.

**2026-12-22 (implementation): the dependency and the hashed directory.** The
host crate takes `plist` for section 3.6's comparison, at the version already
locked, so the lock gains an edge and no package. `packaging/` joins the
index's hashed inputs before its files exist, so no later edit to them goes
unseen. The policy guard keeps both in a change of their own.

**2026-12-22 (implementation): the service's rules and the bundle's lists.**
`statecraft-host::service` holds, as pure functions, section 3.4's
preconditions in their order, the `enable` confirmation, the systemd unit
and section 3.6's `service-changed` comparison; `packaging/macos/` holds the
`Info.plist`, with a version placeholder the packaging step fills, the agent
list and the empty entitlements. Where the text was silent: a list that does
not parse, or is not a dictionary, is `service-changed`, never equal; a
program path holding a control character or a dollar sign is refused, since
systemd expands variables in arguments but not in the path it executes; a
`LANG` holding a control character is refused. No verb calls this yet, and
nothing is registered, built, signed or published. The verbs, the check's
place in the updater, and the bundle's build and signing remain.

**2026-12-24 (owner's decisions, "1 same team" and "3 b"): the signing team and the
updater key.** Item 1: the team the prototype released under, with a Developer
ID Application certificate. Item 3: a new updater key for this repository, not
the prototype's. This replaces spec 121's decision of 2026-12-09 on that one
point: its key stays compiled in, and it is a new one. The recommendation had
been the prototype's key, so that a prototype host could take the first bundle
through its updater. It cannot: spec 193 section 3.3 found that the prototype
reads another channel and another manifest form, and takes only a version above
its own. Cost: the first bundle is installed by hand on every host. Neither the
certificate nor the key exists yet, so nothing is signed and every host update
is still refused.

**2026-12-25 (implementation): the three verbs.** `status --json` holds
`manager` (`launchd`, `systemd`), `registered`, `running` and `linger` (`yes`,
`no`, `unknown`; `linger` is `none` on macOS), `state` (section 3.4's words,
`none` or `unknown`), and `pid` and `program` (the value, `none` or
`{"absent":"unreadable"}`). `not-registered` is `registered` `no`. A command
that fails or does not parse is `unknown`, never `no`. Where the text was silent:

- **Enable.** An effective user `id -u` does not tell is `root-refused`; an
  enrolment that cannot be read is `not-enrolled`. Another answer at the
  prompt exits 2, `not-confirmed`. A failed step exits 4 and is named, and what
  it left is for `disable`. Success is claimed only when the user manager
  answers that it holds this file, enabled.
- **The unit's place** is `systemd/user` under an absolute `XDG_CONFIG_HOME`,
  else under `~/.config`. A link or other non-regular file there is refused,
  `unit-not-ours`; a directory above it may be a link. A regular file is replaced.
- **Disable** refuses a unit the manager holds from another path. It answers
  `removed`, `true` only when the manager answers that the unit is gone. With
  no readable answer from the manager it changes nothing and exits 4.
- **macOS.** `status` reads `launchctl print` alone, which shows only loaded
  agents: a loaded one is `enabled`. An absent one is `registered` `no` when no
  `/Applications/Statecraft.app` exists, and `unknown` when one does, since it
  may wait for approval or be switched off. A bundle's agent is printed with no
  program path, so `program` is then unreadable. `enable` from the bundle
  refuses `registration-not-built`, and so does `disable` unless `registered`
  is `no`. The two states only `SMAppService` can tell, `requires-approval` and
  `disabled-by-user`, are never answered.

## 6. Open for the owner

Every item is closed by the owner (section 5): items 2 and 4 to 9 on 2026-12-22
as recommended, items 1 and 3 on 2026-12-24. Each is kept as a numbered item so references to it hold.

1. **The Apple team and the Developer ID Application identity.** Closed: the
   recommendation. The team the prototype released under, with a
   Developer ID Application certificate created by its Account Holder and
   held only as `release` environment secrets.
   Consequence: until the certificate exists, the signing job cannot run, no bundle set is
   published, and spec 057's set is unaffected; the team is compiled in
   (spec 121 section 3.8 rule 1), so changing it later means a host
   installs by hand.

2. **The notarization credential.** Closed: an App Store Connect API team key
   with the lowest role that can notarize.

3. **The updater signing key.** Closed: (b).
   (a) The prototype's key, as spec 121's 2026-12-09 decision kept it for
   the first release. (b) A new key for this repository.
   The recommendation had been (a); section 5 says why it did not hold.
   Consequence: with (b), every prototype host installs the first bundle by
   hand.

4. **The bundle and worker identifiers.** Closed: `ing.statecraft.app` and
   `ing.statecraft.app.worker`.
5. **Release signing and `F-03`.** Closed: Developer ID signing, notarization
   and the updater key are repository delivery under the 2026-10-20 `F-02`
   narrowing, and nothing of `F-03` is lifted.
6. **Bundle architectures.** Closed: universal.
7. **What the bundle is.** Closed: the CLI and worker only, with no window.
8. **A login item outside the bundle on macOS.** Closed: refused
   `not-installed-from-bundle`.
9. **Spec 121's reference to "032".** Closed: spec 121 names this spec.

## Verification

No command is declared until the implementing changes write the tests V-1
names; a filter that matches no test would pass with none run.
