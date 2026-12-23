---
id: "121-host-mode-and-hub-login"
title: "A host logs in to the hub in the platform cell, and in host mode reports itself, executes relayed decisions through the existing verbs, and applies an update the owner approved"
status: approved
implementation: pending
created: "2026-12-05"
summary: >
  Amends specs 006 and 039. A host enrols with the hub in the platform cell
  through spec 038's device grant and, in host mode, runs one worker that
  registers by its first heartbeat, reports its state as one
  statecraft-cli/host-state/v1 value, applies the hub's directives, and
  executes a closed set of relayed decisions through the existing verbs as
  the person who decided. Granting acts need an issuer-signed human-act
  record the host verifies under its pinned root, at assurance idp or
  passkey; withdrawing acts need only the cell's session-confirmed record. A relayed
  dispatch is not admitted. The worker is a per-user
  login item listening on no port, which spec 039 section 3.1 excluded and
  this spec amends for it alone. A signed update is verified on the host
  and applied only after an approval the host can check.
amends:
  - "006-command-surface"
  - "039-local-cockpit-authority"
depends_on:
  - "001-boundaries-and-authority"
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "038-hosted-client"
  - "039-local-cockpit-authority"
  - "050-local-halt"
  - "053-operator-input-record"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "106-loop-stop-and-operator"
# The dependency lines the implementation changes, each named here beside the
# change that makes it (spec 044 section 3.3 as specs 072 and 079 read it):
# "crates/statecraft-host/Cargo.toml" and
# "crates/statecraft-update-verify/Cargo.toml" are the two new crates'
# manifests; "crates/statecraft-cli/Cargo.toml" takes the host crate by path;
# "crates/statecraft-hosted/Cargo.toml" and
# "crates/statecraft-envelope/Cargo.toml" take what the hub routes and the
# human-act check need; "Cargo.lock" gains those edges and packages.
# The two crates this spec owns (section 2). A crate not yet written is
# marked planned; the change that creates it removes its mark.
# `planned: true` is spec-spine's declared-ahead claim (its spec 063, in every
# release since this repository's pin): a planned unit is a declared state,
# not an unresolved one, so `index check --fail-on-unresolved` still refuses
# any claim that is merely broken, and a spec at `implementation: complete`
# that carries one is refused. Spec 083 claimed `crates/statecraft-loop/` so.
establishes:
  - { kind: directory, path: "crates/statecraft-host/" }
  - { kind: directory, path: "crates/statecraft-update-verify/" }
extends:
  # The hub's host routes (heartbeat, ack, retire) and a credential store at
  # a named directory, since this is the only crate that speaks HTTP to a
  # cell (section 2).
  - { spec: "038-hosted-client", unit: { kind: directory, path: "crates/statecraft-hosted/" }, nature: additive }
  # The `host` verb group: `host login`, `host logout`, `host status` and
  # `host run` (section 3.12).
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # The host's check of a relayed act's issuer-signed human-act record by
  # platform draft 009 section 3.10 (section 3.6 rule 4), pure, beside the
  # bundle reader that already reads that record kind.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "host login --hub <origin> obtains a credential through spec 038's device grant and discovery rules, against one named cell, and stores it owner-only under the host directory, separate from any project's spec 038 credential; no token reaches any output, record or repository. The issuer root the host pins comes only from a public pin file the person names with --issuer-root, never from the cell's discovery answer, a hub reply or a relayed body."
    anchor: "3-2-logging-in-to-the-hub"
  - id: "R-2"
    kind: requirement
    text: "host run is one process per host user that dials only the enrolled hub, listens on no port, executes nothing of its own, and reaches every effect by invoking an existing verb of this binary as a child it does not detach; when it exits, each child ends under that verb's own supervision and recovery contract."
    anchor: "3-4-the-worker"
  - id: "R-3"
    kind: requirement
    text: "Each heartbeat carries the host id, the binary version, the applied directive generation, each delivery outcome, and one statecraft-cli/host-state/v1 value (registered projects with the cell RepositoryId where known, lanes, live attempts, open questions by id, tool name and input digest only, halt state with its halt head, staged update, loop state, provider versions), read only through the verbs' --json answers; a fact the host cannot read is reported absent with the reason, never inferred."
    anchor: "3-5-what-the-host-reports"
  - id: "R-4"
    kind: requirement
    text: "The host executes only the closed set of relayed acts in section 3.6, each mapped to one existing verb invoked with the operator platform draft 009 derives from the act's actor, the relayed act's identity in the reason, and spec 126's expected-state operands where the verb takes them; anything outside the set, or an act the local verb refuses, is answered refused with the verb's own reason, and every delivery is answered exactly once with an outcome of ok, refused or failed and a reason word."
    anchor: "3-6-relayed-decisions"
  - id: "R-5"
    kind: requirement
    text: "A relayed act of a granting kind of platform draft 009 (call.allow, run.decide land, repository.resume, host.update, spec.ratify) is executed only when it carries an issuer-signed human-act record the host verifies by platform draft 009 section 3.10 against the platform issuer root it pins, including that verified_at lies in [issued_at, not_after], at assurance idp (identity-provider attested, until platform draft 009 M-1) or passkey, and the host records which; an act of a withdrawing kind (call.deny, repository.halt, review.hold) is executed on its session-confirmed record over the hub's authenticated channel alone; a signature the host cannot verify is refused, never downgraded."
    anchor: "3-6-relayed-decisions"
  - id: "R-6"
    kind: requirement
    text: "A relayed dispatch (platform draft 009's run.dispatch, or any delivery that would start work) is refused dispatch-not-admitted and nothing is invoked; dispatch stays at the local run and loop run verbs, and spec 003 section 3.7's one live attempt per repository is unchanged."
    anchor: "3-7-dispatch-is-not-admitted"
  - id: "R-7"
    kind: requirement
    text: "An update is applied only when the host itself verified the staged archive (updater signature, Developer ID team and identifiers, notarization, a strictly newer non-pre-release version), the relayed host.update approval names exactly that version and the release revision the verified manifest names, and lists this host or all hosts, and no question is open; the swap is two renames on one volume and the previous bundle is kept."
    anchor: "3-8-the-signed-update"
  - id: "V-1"
    kind: verification
    text: "Against a loopback test cell: login stores a credential no output contains; the worker answers each relayed act by invoking the mapped verb with the named operator; an unsigned grant is refused and a session-confirmed hold or pause is executed with its expected-state operands; a relayed dispatch and an act outside the set are refused; each outcome reaches the hub in the next heartbeat's acked; a paused directive refuses admission host-paused, a local host resume leaves it paused, and the next heartbeat reports its generation; an update with a wrong release revision, a host list without this host, a wrong team, an older version or an open question is refused and nothing is swapped."
    anchor: "3-13-observable-negative-cases"
    inputs:
      - "crates/statecraft-hosted/src/grant.rs"
      - "crates/statecraft-hosted/src/credential.rs"
      - "crates/statecraft-cli/src/commands.rs"
---

# 121: Host mode and hub login

## 1. Purpose

The owner's Control Center canvas has four rows this corpus does not
specify. Each is answered here, and the part of each that is not host mode's
is named.

| Canvas screen | Row | Canvas state | What this spec owns |
|---|---|---|---|
| Estate | `statecraft login --hub` | missing | The verb (section 3.2) and the credential (section 3.3). |
| Estate | Signed update approved by the owner | prototype | Staging, verification and applying on the host (section 3.8). The approval itself is the hub's. |
| Work | Choose the host | missing | The facts a desk would choose from (section 3.5). A relayed dispatch is not admitted (section 3.7), so no choice reaches a host through the hub yet. |
| Runs | Pause, Esc, Ctrl C, live pane, Wall view | prototype | Pause, resume and stop for judged runs (section 3.6). Esc, Ctrl C, the live pane and the Wall view belong to interactive panes (section 3.9), which this spec does not specify. |

Product direction is the owner's of 2026-11-18 and 2026-11-19 and is taken
as given: the product is Statecraft; a machine that runs agents is a host;
the hub (coordination and phone arbitration) folds into the Statecraft
platform cell and uses the cell's identity, Rahi with rauthy, with no
separate token or passkey store; the Mac half (app, worker, CLI) belongs to
this repository; execution stays on hosts and the hub only coordinates. The
canvas adds that the phone decides and does not author and that dispatch is
desk-only; the prototype seat let the phone start work. The owner deferred
that direction on 2026-12-05 (ruling R2), so nothing here rests on either
answer: no relayed act carries text, no relayed dispatch is admitted, and
section 6 item 8 holds the question.

Prior art is the ungoverned prototype `statecraft-seat` at `66d421f`
(crates `host-proto`, `host-worker`, `update-verify`; `docs/host-setup.md`,
`docs/release.md`, `docs/briefs/step5.md`): a worker that only dials out, a
closed command set, and an update verified on the host and approved on the
phone. Its hub-minted host token gives way to the cell's device grant, as
that brief's "Constraints from what comes later" anticipated.

## 2. Territory

No file is claimed: an unwritten crate would fail `index check
--fail-on-unresolved`, and `extends` edges on a draft would make the
coupling gate refuse every change to those crates until ratification (as
spec 102 section 2 records). The implementation's pull requests declare:

- a new crate, `crates/statecraft-host/`: the worker loop, the host
  directory, the update channel fetch and the swap, claimed in this spec's
  `establishes` by the change that writes it;
- the prototype's `update-verify` crate, moved intact as the owner's
  graduation plan says, as `crates/statecraft-update-verify/`, claimed the
  same way;
- `crates/statecraft-hosted/` (spec 038): the hub routes, since that crate is
  the only one allowed to speak HTTP to a cell;
- `crates/statecraft-cli/` (spec 006): the `host` verb group.

The macOS app bundle, its login-item registration and the release workflow
that signs it are not in this repository today; section 6 item 7 names the
question that brings them.

## 3. Behavior

### 3.1 Words and names

- **Host**: one user account on one machine, running this binary. A host id
  is generated once and kept in the host directory.
- **Hub**: the coordination service inside the platform cell (platform draft
  008, "hub in the cell"), reached at the cell's origin.
- **Desk**: a person's interactive surface on a host (spec 039's cockpit and
  its successors).
- **Phone**: the person's decision surface (platform draft 010). Which
  surfaces may author dispatch is open (section 6 item 8); this spec admits
  no relayed dispatch and no relayed text from any surface.
- **Host directory**: `~/.statecraft-host/` (owner ruling of 2026-11-19),
  mode `0700`, resolved by one function. It holds host-scoped state only. Run,
  loop, halt and review records stay where specs 002 and 003 put them, in the
  product home `~/.statecraft/`.
- **The binary** is `statecraft-cli` (spec 006 section 3.5). The canvas
  writes `statecraft`; that spelling waits on `D-01`'s naming half, and
  nothing here depends on it. The canvas's `statecraft login --hub <cell>` is
  `statecraft-cli host login --hub <origin>`.

### 3.2 Logging in to the hub

```
statecraft-cli host login --hub <origin> [--issuer-root <file>]
statecraft-cli host logout
statecraft-cli host status [--json]
```

1. `<origin>` follows spec 038 section 3.1 rule 1: `https://<host>`, no path,
   no userinfo, never inferred. Plain `http` is admitted only for a literal
   loopback origin, as spec 038 section 5 records for its tests.
2. Discovery, the issuer check, the device grant, polling, `slow_down`,
   `access_denied`, `expired_token` and the token checks are spec 038
   sections 3.1 rule 2 and 3.2, unchanged.
3. The client id is the cell's public native client that spec 038 already
   uses. The scope is the host scope platform draft 008 declares in its
   manifest section, `hub:host`; the binary carries it as a constant and
   requests exactly it (section 5, 2026-12-05). Spec 038's
   `.statecraft/hosted.json` is not read for the host's client, scopes or
   origin: a host is not a project. Section 3.5 reads only a project's
   repository id from it.
4. Login sends the hub nothing beyond the grant. The host is registered by
   the first heartbeat of `host run` (platform draft 008 B-6), which binds the
   host id to the tenant and subject of the person who completed the grant;
   no enrolment route exists. A heartbeat for this host id from another
   person is refused by the hub, so a second person's login takes effect only
   after `host logout`.
5. `host logout` first asks the hub to retire the host id (platform draft 008
   section 3.4, `POST /api/hub/hosts/{hostId}/retire`), then revokes and
   deletes as spec 038 section 3.3 rule 4 does. A retire the hub does not
   answer is reported, and the credential is still revoked and deleted. A
   running worker sees the credential gone at its next request and stops
   with `logged-out`.
6. `host status` reads only the host directory and answers: the enrolled
   origin, the person, the host id, the pinned issuer root's digest or
   `none`, whether a worker runs, its last contact, the last directive
   generation applied, the staged update and the last update result. It
   sends no request.
7. **The issuer root pin.** `--issuer-root <file>` names a public pin file
   holding the platform issuer's root set in platform spec 004 B-4's file
   form, which the person obtained independently of the cell (owner's
   decision of 2026-12-06, section 5). It is read under spec 036's
   independent-pin rule: the root a host pins never comes from the cell's
   discovery answer, a hub reply or a relayed body, and is not compiled
   into the release. Login reads the file before it sends anything; a
   symbolic link, a file that is not regular, one over 1 MiB, or one that
   does not parse as a root set is refused `issuer-root-invalid`, exit 2,
   and nothing is sent or stored. A valid file is copied into the host
   directory as `issuer-root.json`, and section 3.6 rule 4 verifies
   granting acts under it. Without `--issuer-root` the host still enrols,
   reports and executes withdrawing acts, and every granting act is
   refused `signature-unavailable` until the person logs in again naming
   one; `host logout` deletes the copy with the credential.

The person who completes the grant needs a principal record holding
`submitter` in a tenant (platform draft 008 B-3; platform draft 013 section
3.4, `tenant(submitter)`); the Rahi role `statecraft_operator` is neither
needed nor read. On
2026-12-05 no person can sign in to the cell through a browser (an
identity-provider CSP defect being fixed in Rahi), so the device grant's
verification page cannot be completed yet, and spec 038's `hosted login` has
never been run. This spec's acceptance therefore runs against a loopback
test cell.

### 3.3 Holding the host credential

1. The credential is `credentials/hub/<origin digest>.json` in the host
   directory, mode `0600`, staged and renamed as spec 038 section 5 records.
   The worker refuses to start when the host directory or `credentials/` is
   readable by group or others.
2. Spec 038 section 3.3 rules 2 (never disclosed) and 3 (late renewal only)
   hold unchanged. A refused early renewal stops the worker with the instant
   it may retry rather than presenting the refresh token.
3. The host credential and a project's spec 038 credential for the same cell
   are separate grants. Logging out of one does not end the other.

### 3.4 The worker

```
statecraft-cli host run [--json]
```

1. **One process.** One worker per host user, enforced by an exclusive lock
   in the host directory. A second refuses `worker-running`.
2. **Dials out only.** It opens no listening socket. It makes requests only
   to the enrolled origin and, for updates, to the channel of section 3.8.
3. **Executes nothing of its own.** Every effect is an invocation of this
   binary's existing verbs as a child process, with an argument vector the
   worker builds from a closed table (section 3.6). No relayed field is a
   program, a path outside a registered project, or a command line.
4. **One execution owner.** A dispatched `run` or `loop run` is owned by that
   child, which keeps spec 002 section 3.20's rule and spec 039 section 3.2's
   "one run has one execution owner". The worker does not detach a child.
   When the worker exits, each child receives the interruption its verb
   already handles, and an attempt left without an outcome goes to
   reconciliation (spec 003 section 3.6.1) as any other.
5. **How it is started.** In a terminal it runs in the foreground until
   interrupted. On macOS it may be registered as the person's login item
   (prototype: `SMAppService`, step 5 part C.2), which starts it at login and
   restarts it when it stops. That is a background process, which spec 039
   section 3.1 excludes; section 3.12 amends that exclusion for this worker
   only.
6. **Local first.** The hub being unreachable blocks no local verb, and no
   local verb consults the worker. An unreachable hub is retried with
   capped backoff; nothing is executed from a queue the worker held while
   offline.
7. **Directives.** Each heartbeat acknowledgement carries platform draft
   008's directives and their generation (B-10), and the hub's
   `storeEpoch` (B-7). The worker keeps the directives of the generation it
   applies, with the `storeEpoch` they came under, in the host directory as
   `directives.json`. With no `directives.json` yet (the first heartbeat,
   or after it was lost), there is no earlier generation to compare, so the
   worker applies the directives as served and keeps their `storeEpoch`.
   When an acknowledgement's `storeEpoch` differs from the one kept, the
   hub restarted or was restored: the worker applies the
   directives as served and does not compare their `generation` with the
   previous epoch's, and cli draft 129's publisher replays (its R-5).
   Cli draft 120's admission reads `directives.json` beside its own
   host record and host limits. `paused` true is a hub pause: while it
   holds, cli draft 120's admission condition 1 refuses `host-paused` as it
   does for a local host pause. The two combine strictest-wins: the host is
   paused while either the hub's `paused` or a local host pause record
   (`host pause <operator> --reason`) holds; a local `host resume` clears
   only the local record, and the hub pause clears only when a later
   generation sets `paused` false (section 5, 2026-12-05). `laneLimit` and
   each of `quotaLimits` (meter names as the host reports them in `quota`:
   `lanes.live`, `lanes.by_adapter.<adapter>`, `lanes.cost_usd`) act only
   as a further lower bound on cli draft 120's host limits; a directive
   never raises a limit `home.json` sets. Once every directive of a
   generation is applied, the next heartbeat reports that generation as
   `appliedGeneration`; a directive the host cannot apply leaves the earlier
   generation reported and is named, with its reason, in the host state's
   `directives` member.

### 3.5 What the host reports

Every heartbeat, at a period the host chooses (default 15 seconds, sent as
`heartbeatSecs`), is platform draft 008 section 3.3's body: `label`,
`platform`, `versions` (this binary's version), `heartbeatSecs`, `doctor`,
`quota`, `appliedGeneration` (section 3.4 rule 7), `acked` (section 3.6,
one outcome per delivery) and `hostState`. The hub keeps the time of the
last heartbeat as the host's presence.

`hostState` is a value of the wire type **`statecraft-cli/host-state/v1`**,
which this spec owns and platform draft 008 validates against (platform
draft 008 section 9 item 4 asked for a cli owner). Its members:

| Member | Content | Read from |
|---|---|---|
| `schema` | `"statecraft-cli/host-state/v1"` | constant |
| `projects` | per registered project: its name, never a path, and `repositoryId`, the cell `RepositoryId` when known, else absent | `project list --json` (spec 002); the id from the project's committed `.statecraft/hosted.json` (spec 038 section 3.1), read at the project's base and used only when its origin is the enrolled origin |
| `lanes` | per lane, cli draft 120's members: `repository` (the project name), `lane` (ordinal), `spec`, `run`, `live`, `scope`; before draft 120 lands, a project's live run reads as lane 1 | `lane list --json` (cli draft 120), else `run list --json` |
| `attempts` | per live attempt: project, run, attempt number, spec, start time | `run list --json` and `run show --json` (spec 003) per project |
| `questions` | per open question: id, project, run, tool name, input digest; nothing else | `run show --json`, the open question records of spec 080 section 3.4 |
| `halt` | per project: the halted scopes, and the halt head (cli draft 126 section 3.3) or `none` | `run list --json` `halt` and `halt.head` |
| `update` | the staged update: version, release revision, archive digest and verification time, or the refusal reason (section 3.8) | the host directory |
| `loop` | per project: the loop's state and its last stop word | `loop show --json` (spec 083) |
| `providers` | per adapter: its version, where a startup record exists | each adapter's most recent startup record (spec 015) |
| `directives` | each directive of the current generation the host could not apply, with a reason word | section 3.4 rule 7 |

The worker reads these through the verbs' `--json` answers (spec 006
section 3.4) and parses no record file. A member it cannot read is sent as
`{ "absent": "<reason word>" }`; it is never filled from an earlier
heartbeat. A halt head is sent as its bare 64 lowercase hex, or `none`: the
worker removes the verb's `sha256:` when it reports, and restores it for
`--expect-halt`. Question text, held input and prompts are not sent; the held
input stays on the host (section 6 item 5). The phone's question cards read
the attention inbox (platform draft 011), whose items cli draft 129's
publisher sends from inside this worker's cycle; the publisher is that
spec's, not this one's.

This report is what a desk's "Choose the host" would offer. No dispatch
reaches a chosen host through the hub (section 3.7).

### 3.6 Relayed decisions

The worker receives acts addressed to its host id as deliveries on each
heartbeat acknowledgement (platform draft 008 section 3.5), of the kind
`statecraft/relayed-act/v1` that platform draft 010 registers under platform
draft 008 B-11. Its body is the act id, the act bytes, the confirmation (for
a granting act its issuer-signed human-act record, entry, signature and
claim, at assurance `idp` or `passkey`; for a withdrawing act its session
confirmation) and the expected-state operands of cli draft 126. The worker
answers each delivery exactly once with `{ deliveryId, outcome,
reason }`, `outcome` being `ok`, `refused` or `failed` and `reason` a word,
in the next heartbeat's `acked` or on platform draft 008's ack route. The
set is closed, and each act kind is platform draft 009's:

| Relayed act | Platform 009 kind (decision) | Class | Verb invoked |
|---|---|---|---|
| allow once | `call.allow` (`allow-once`) | grants | `run answer <path> <run-id> <question-id> allow <operator> <reason>` (spec 080 section 3.5) |
| deny | `call.deny` | withdraws | `run answer <path> <run-id> <question-id> deny <operator> <reason>` |
| land | `run.decide` (`land`) | grants | `review land <path> <run-id> <operator> <reason> --expect-attempt <n> --expect-acceptance <d> --expect-decision <d>` (spec 082; cli draft 126) |
| hold | `review.hold` | withdraws | `review hold <path> <run-id> <operator> <reason> --expect-attempt <n> --expect-acceptance <d> --expect-decision <d>` (spec 082; cli draft 126) |
| pause | `repository.halt`, scope `dispatch` | withdraws | `halt <path> --scope dispatch <operator> <reason> --expect-halt <head>` (spec 050; cli draft 126; platform draft 010 section 3.2) |
| stop | `repository.halt`, scope `all` | withdraws | `halt <path> <operator> <reason> --expect-halt <head>`, all scopes (spec 050 section 3.4 cancels the live attempt; platform draft 010 section 3.2) |
| resume | `repository.resume` | grants | `resume <path> [--scope <scope>]... <operator> <reason> --expect-halt <head>` (spec 050; cli draft 126) |
| dispatch | `run.dispatch` | grants | none: refused `dispatch-not-admitted` (section 3.7) |
| ratify | `spec.ratify` (`approved`) | grants | `spec ratify <path> <spec-id> --head <commit> --act <file> <operator> <reason...>` (cli draft 130 sections 3.1, 3.4; platform draft 010 B-3) |
| check update | no act | neither | section 3.8, fetch only |
| apply update | `host.update` (`approve`) | grants | section 3.8 |

Platform draft 009 splits hold out of `run.decide` as `review.hold`, in
the withdrawing class, and the owner decided on 2026-12-06 that hold needs
no passkey (platform draft 009 section 5). This spec executes hold as a
withdrawing act. Hold carries no `--finding`, so every finding is carried,
as platform draft 010 says.

1. **The operator.** `<operator>` is platform draft 009's `actor.operator`
   (the Rahi session's email, verbatim), read from the act bytes and passed
   unchanged, as one argument vector element and never through a shell. An
   `actor.operator` outside platform draft 009's set (1 to 254 bytes of
   printable ASCII, 0x21 to 0x7E; owner's decision of 2026-12-06) is
   refused `operator-invalid` and nothing is invoked. It is never the
   enrolled person unless that person decided. The reason is the person's
   reason followed by `relayed <act id> from <origin>` (and, for a granting
   act, `assurance <idp|passkey>`, rule 4), so the record alone shows the act
   was relayed.
2. **The local verb decides.** The worker re-validates nothing the verb
   validates; it passes the verb's refusal back as the answer. `review land`
   still requires an acceptance in force, `run answer` still requires an
   open question, and a moved record is the verb's `stale` refusal with
   cli draft 126's reason word, and so on.
3. **Expected state.** The `--expect-*` operands are taken from the act's
   subject where platform draft 009's kind carries them (`run.decide`'s
   attempt, acceptance record digest and decision in force; the halt kinds'
   halt head), else from the relayed body. They are always passed; an act
   for `land`, `hold`, `pause`, `stop` or `resume` that carries none is
   refused `expectation-missing` and nothing is invoked.
4. **Grants need a verified record.** A granting act is executed only
   when its relayed body carries the issuer-signed human-act record (entry,
   signature and claim; platform draft 009 B-7) and the host checks it by
   platform draft 009 section 3.10: the issuer signature under the platform
   issuer root the host pins (step 1), `Hash::of(act)` equal to the act id
   (step 2), and the issuer's `verified_at` within `[issued_at, not_after]`
   (step 4). The record's assurance is `idp` (attested by the identity
   provider, as every granting act is until platform draft 009 M-1, deferred
   by the owner on 2026-12-05) or `passkey`; for `passkey` the host also
   repeats step 3 (the assertion under the credential key the record
   carries) and requires `assertion: pass`. Both assurances are executed,
   with `binding: cell-attested` and `authority: cell-attested` accepted,
   which is what a host can know. The host records which assurance it
   executed in the act's reason (`relayed <act id> from <origin> assurance
   <idp|passkey>`). The owner may later require `passkey` for some kinds;
   the host then refuses such a kind at `idp` with `assurance-insufficient`,
   and nothing else here changes. The host never compares the window with
   its own clock, so an act delivered after a slow heartbeat is not refused
   for its age. The platform issuer root is the only thing a host pins; it
   pins no per-person key. The act's `cell` must be the enrolled origin. A
   record that is present and does not verify is refused
   `signature-invalid`, never executed as if unsigned. A granting act is
   refused `signature-unavailable` when it carries no issuer-signed record,
   while platform draft 009 is not built, and while no issuer root is pinned
   (section 3.2 rule 7). A withdrawing act is executed on its
   session-confirmed record (`assurance: session`) over the hub's
   authenticated channel alone: a compromised hub can then only stop work,
   never start, allow, land or install anything. Because the host does not
   judge the window by its clock, it judges replay by the act id: the
   worker keeps every act id it has answered, whatever the outcome, in the
   host directory as `acts-answered`, append-only and never pruned while
   the host is enrolled, and checks and appends under one lock before it
   invokes any verb. An act id already there is answered `refused
   act-replayed` and nothing is invoked, so a hub that kept an old granting
   record cannot spend it twice. The expected-state operands of cli draft
   126 still refuse an act whose subject has moved. Platform 004 A-03 (one
   issuer key, reviewers hold none) is unchanged: this signature is separate
   from it, and this spec only consumes it.
5. **No text is relayed.** Spec 053's `input note` and `input command` are
   not in the set; spec 053 section 3.5's "local only" stands, and nothing
   the phone sends can become text a session reads.
6. **Decision words.** The relayed words are spec 082's `land` and `hold`.
   Platform spec 005 has `approve` and `request-changes`, and its B-8 says a
   decision causes no merge. Recording a relayed act in the cell is platform
   draft 009's (its act record, B-7); the hub holds no decision (platform
   draft 008 B-13). This spec only executes the local verb, which
   records a decision and publishes nothing (`land open` is a separate verb
   that only a dispatched `loop run` invokes, under `F-02` as read on
   2026-12-03).
7. **The project.** Every act except `check update` and `apply update`,
   which are host-wide, names its repository by the cell `RepositoryId` in
   its platform draft 009 subject. The worker maps it to the registered
   project whose `repositoryId` the host state reports (section 3.5) and
   resolves `<path>` from `project list`; an id that no registered project
   maps to, or that two map to, is refused `project-unknown` and nothing is
   invoked. Run, question and
   finding ids are passed to the verb as relayed, so an id that does not
   belong to that project is the verb's own refusal.

### 3.7 Dispatch is not admitted

1. A relayed `run.dispatch` (platform draft 009 defines the kind and admits
   none), or any delivery that would start a `run` or `loop run`, is
   answered `refused dispatch-not-admitted`, and nothing is invoked. This is
   the only behaviour, whoever authored it and on whatever surface.
2. Why: platform `F-02` defers hosted dispatch, platform draft 008 B-12
   lets no delivery kind start work, and which surfaces may author dispatch
   is the deferred owner question of section 6 item 8 (ruling R2). Admitting
   it needs the owner to lift `F-02` and rule on that question; the spec
   that admits it then states its rules.
3. Dispatch stays at the local `run` and `loop run` verbs. Spec 003 section
   3.7 is unchanged: one live attempt per repository. Lanes are cli draft
   120's, and `F-10` stands here.

### 3.8 The signed update

The update replaces the host's application bundle, which after graduation
carries the app, the worker and this binary.

1. **Channel.** The release channel is GitHub Releases of the public
   repository the release workflow publishes to (owner ruling 2026-11-19).
   The manifest address, the archive address pattern, the redirect host
   list, the Developer ID team, the bundle and worker identifiers and the
   updater public key are compiled in. No file, variable, flag or hub reply
   changes any of them.
2. **Stage and verify.** On start, every 6 hours, and on a relayed `check
   update`, the worker fetches the manifest; a newer version's archive is
   downloaded into `updates/staged/` and verified in this order: the
   updater signature over the archive bytes, one bundle with no escaping
   entry, the bundle and the worker signed by the team under their
   identifiers, notarization checked offline, and a version strictly newer
   than the running one and not a pre-release. This is the prototype's
   `update-verify::verify`, moved intact. The manifest names each version's
   release revision, which section 3.8 rule 4 compares with the approval. A
   host never reports a version staged that it has not verified; a refusal
   is reported by its reason.
3. **Approval.** A person holding `tenant(owner)` (platform draft 013
   section 3.4) approves one version for a list of hosts or `"all"` as one
   platform draft 009 `host.update` act, subject `{ release: RevisionId,
   version, hosts: [HostRef] | "all" }`, whose effect is platform draft
   012's `statecraft/host-update-approval/v1`. The act reaches this host as
   a relayed act (section 3.6) carrying no address and no file. The host
   verifies it as section 3.6 rule 4 requires (this is the host-side check
   the prototype deferred to graduation, its step 5 owner ruling 3).
4. **Apply.** The worker refuses `host-not-named` unless `hosts` is `"all"`
   or lists this host id; `nothing-staged` unless `version` is the staged
   version; and `release-mismatch` unless `release` is the release revision
   the verified manifest names for it. It refuses `questions-open`
   while any question of a live attempt on this host is open; verifies the
   staged archive again; swaps by two renames on one volume, the installed
   bundle to `updates/previous/` and the verified one into place, undoing
   the first if the second fails; writes `updates/last.json`; answers `ok`;
   and exits. A host never goes back through the updater; going back is by
   hand from `updates/previous/`.
5. **Live attempts.** Whether the worker waits for them to end before
   applying is section 6 item 4.
6. **Development builds** answer `not-installed-from-bundle` and never
   update themselves.

### 3.9 Interactive panes and judged runs

The canvas's sessions are interactive `tmux` panes a person steers. This
corpus's runs are print-mode sessions under a recorded work order and
budget (spec 080 sections 3.1 and 3.7), judged by spec 082. They are two
kinds of session, and this spec settles the split for everything the hub
dispatches:

- **Hub-dispatched work is always a judged run**: `run` or `loop run`
  through the adapters, with a work order, a budget, acceptance and review.
  The hub never starts an interactive pane, and nothing it dispatches runs
  outside a run record.
- **Interactive panes are human-steered** and are started at the desk. They
  produce no run record and no acceptance, and nothing in them is judged.
  Esc, Ctrl C, the live pane and the Wall view act on them; their keys and
  screen capture are a later spec's (section 3.11), which may reuse this
  worker's transport.
- A judged run has no pane; its controls are section 3.6's pause, stop
  and resume, through spec 050's halt record.

### 3.10 Surfaces that exist today

| Surface | Where |
|---|---|
| Device grant, discovery, credential custody, revocation | spec 038 sections 3.1 to 3.3; crate `statecraft-hosted` |
| The cell's public native client and bearer routes | Rahi 038, cited by spec 038 section 1 |
| `run answer ... allow\|deny <operator> <reason>` | spec 080 section 3.5 |
| `review land`, `review hold`, `review show --json` | spec 082 |
| `halt`, `resume` with `--scope` and the `dispatch` scope | spec 050 sections 3.2 to 3.5 |
| `run`, `run list`, `run show`, `run events` with `--json` | specs 003, 048, 080 |
| `loop run`, `loop show --json`, the operator of each step | specs 083, 106 |
| `project list --json`, `work list --json` | specs 002, 003 |
| `--json` as the same value as the human answer | spec 006 section 3.4 |

### 3.11 Surfaces that do not exist

| Missing surface | Owner |
|---|---|
| Hub routes: heartbeat (which registers), retire, deliveries on the heartbeat acknowledgement, the ack route and `acked` with an outcome, validation of `hostState` against this spec's type | platform draft 008 |
| The host scope `hub:host` in the cell's manifest | platform draft 008 |
| The relayed-act delivery kind `statecraft/relayed-act/v1` and its body | platform draft 010 |
| The act kinds (granting and withdrawing), their canonical bytes, `actor.operator`, the issuer root a host pins, and recording a relayed act in the cell | platform draft 009 |
| The `--expect-*` operands and the halt head | cli draft 126 |
| The host pause record and the host limits a directive lowers | cli draft 120 |
| The phone's decision screens; the inbox and its update item | platform drafts 010 and 011 |
| Publishing inbox items from this worker | cli draft 129 |
| Admitting a relayed dispatch | none until the owner lifts `F-02` and rules section 6 item 8 |
| A `relayed` structured member on `run answer`, `review land`, `review hold`, `halt` and `resume` records, in place of the reason suffix | this spec's implementation, extending specs 080, 082 and 050 |
| A provider executable's version without launching a session | spec 004, or this spec's implementation |
| The macOS bundle, login item and signed release workflow in this repository | the distribution spec spec 039 section 3.3 requires (founding row AG, `175-distribution-and-host-service`) |
| Interactive panes: start, keys, screen capture, Wall view | a later cli spec |
| Parallel lanes on one host | cli draft 120 |

### 3.12 The amended specs

- **Spec 039 section 3.1** granted no exception for a hosted control plane,
  a background daemon or a detached run. This spec amends it for exactly
  one process, section 3.4's worker: a per-user process, started in a
  terminal or as the person's login item, that listens on no port, dials
  only the enrolled cell and the compiled-in update channel, and executes
  only through the existing verbs as children it does not detach. A
  detached run, a scheduler, a work queue on the host and any other
  background process stay excluded.
- **`F-01`.** This spec needs `F-01` lifted for exactly these acts against
  one named cell: the host's device grant, the heartbeat that registers and
  reports, retire, receiving the relayed acts of section 3.6 and answering
  them. It lifts nothing for dispatch, which `F-02` holds (section 3.7).
  Per owner ruling R4 of 2026-12-05, the lift was decided at this spec's
  ratification and is recorded in the founding record as spec 038's was
  (section 5, 2026-12-09).
- **Spec 006** gains the `host` verb group: `host login`, `host logout`,
  `host status` and `host run` here. The group is open to other specs'
  subverbs, each declared by its own spec: cli draft 120's `host pause` and
  `host resume`, and cli draft 127's `host key` verbs.

### 3.13 Observable negative cases

| Case | Required result |
|---|---|
| `--hub` with a path, userinfo or non-loopback `http` | Usage refusal, exit 3; nothing sent. |
| Host directory or `credentials/` readable by group or others | The worker refuses to start. |
| A second worker for the same user | Refused `worker-running`. |
| Any output of any `host` verb | Contains no token bytes. |
| `--issuer-root` naming a symbolic link, a non-regular file, a file over 1 MiB, or a file that is not a root set | Refused `issuer-root-invalid`, exit 2; nothing sent or stored. |
| A relayed act whose `actor.operator` is empty, longer than 254 bytes, or holds a byte outside 0x21 to 0x7E | `refused operator-invalid`; nothing invoked. |
| A relayed act whose act id the host has already answered (section 3.6 rule 4) | `refused act-replayed`; nothing invoked. |
| A relayed act outside section 3.6's set | Answered `refused unknown-act`; nothing invoked. |
| A relayed act whose `RepositoryId` no registered project maps to | `refused project-unknown`; nothing invoked. |
| A relayed `land`, `hold` or `allow once` naming a run or question id the project does not hold | The verb's own refusal, passed back. |
| A granting act with no issuer-signed record | `refused signature-unavailable`. |
| A granting act whose record verifies at assurance `idp` | Executed; the reason records `assurance idp`. |
| A granting act whose signature does not verify | `refused signature-invalid`. |
| A granting act delivered after `not_after` whose `verified_at` lies in the window | Executed; the host's clock is not compared. |
| `hold`, `deny` or `pause` with a session confirmation and no passkey assertion | Executed; the record names the relay. |
| `land`, `hold`, `pause`, `stop` or `resume` with no expected-state operands | `refused expectation-missing`; nothing invoked. |
| An expected-state operand the record has moved past | The verb's `stale` refusal with cli draft 126's reason word, passed back. |
| `land` on a run whose acceptance is not `accepted` | The verb's own refusal, passed back. |
| A relayed `run.dispatch`, or any delivery that would start work | `refused dispatch-not-admitted`; nothing invoked. |
| A delivery answered | Exactly one `{ deliveryId, outcome, reason }` reaches the hub. |
| A `paused` directive | Admission refuses `host-paused`; the next heartbeat reports the generation applied. |
| A local `host resume` while the hub's `paused` holds | The local record is cleared; the host stays paused until the hub lifts it. |
| A `laneLimit` above the `home.json` limit | No effect; the lower limit stands. |
| Apply update whose `hosts` omits this host | `refused host-not-named`; nothing swapped. |
| Apply update naming another release revision | `refused release-mismatch`; nothing swapped. |
| A staged archive signed by another team, not notarized, or not newer | Not staged; the refusal reason is reported. |
| Apply update while a question is open | `refused questions-open`; asked again by the hub later. |
| Hub unreachable | Local verbs unaffected; nothing executed from an offline queue. |

## 4. Out of scope

- The hub, its routes and its storage (platform draft 008), and recording
  relayed acts as platform evidence (platform draft 009).
- The human-act signature scheme (platform draft 009). This spec only
  requires one before executing a granting act.
- Publishing inbox items (cli draft 129), which runs inside this worker.
- The phone's screens and push (platform drafts 010 and 011), and the desk's
  screens (cli draft 122 and specs 080 to 106).
- Interactive `tmux` panes and their keys, live pane and Wall view.
- Parallel lanes and more than one live attempt per repository (cli draft
  120; `F-10`).
- More than one hub per host, and federation.
- Memory and aicortex (`I-08`, `F-08`): nothing here reads or writes memory.
- Linux and Windows hosts' login-item mechanisms; the worker itself is
  portable, the update path is macOS only.
- Producing a signed release. The release workflow and its key custody are
  the distribution spec's.

## 5. Resolved decisions

**2026-12-05: the verb group is `host`, not `hosted`.** Spec 038's verbs
take a project path and read its committed `hosted.json`; a host is not a
project. A separate group keeps spec 038's refusal "no such verb" for
approve, merge or dispatch under `hosted` true.

**2026-12-05: the host scopes are a compiled constant.** Spec 038 O-1
rejected values read from the cell and values held per operator, because two
checkouts would present different clients. A host has no checkout; the
binary that speaks the host routes is the one place the scopes it needs are
known. A cell that declares other scopes refuses the grant, which is the
correct failure.

**2026-12-05: host state in `~/.statecraft-host/`, records in the product
home.** The owner ruled the host directory on 2026-11-19. Records a verb
writes stay where their own specs put them, so a relayed act and a terminal
act leave the same record.

**2026-12-05: grants need a signature, withdrawals do not.** The prototype's
hub enforced approval alone (step 5, Security). Requiring a signature on
every act would let a hub outage stop a person from pausing a runaway run;
requiring none would let a compromised hub land code. The asymmetry keeps
the safe direction always available. Platform draft 009 records a
withdrawing act as a session-confirmed record, so both classes leave a
record in the cell.

**2026-12-05: a hub pause and a local pause combine strictest-wins.** The
host is paused while either platform draft 008's `paused` directive or a
local host pause record of cli draft 120 holds. A local `host resume`
clears only the local record; the hub pause clears only when the hub's
generation lifts it. Neither surface can therefore undo the other's
withdrawal, which keeps the safe direction of the grants-and-withdrawals
decision above: lifting a pause needs the party that set it.

**2026-12-05: reconciled with the other screen drafts.** Registration is
the first heartbeat and logout retires (platform draft 008 B-6 and section
3.4), so no enrolment or unbind route is asked for. This spec owns the
heartbeat's host-state wire type, `statecraft-cli/host-state/v1`, and the
host applies platform draft 008's directives as further bounds on cli draft
120's admission.
The window check is platform draft 009 section 3.10 step 4, never the host's
clock, because delivery waits up to one heartbeat interval. Relayed acts
always carry cli draft 126's operands, and hold drops `--finding`.

**2026-12-05: the operator is the person who decided.** Spec 106 requires
every step to name its operator. The enrolled person runs the worker; the
deciding person made the act, and the record must say who.

**2026-12-05: the seam between panes and runs** (section 3.9) is settled
as the owner's recommended split, because it decides what a relayed act may
reach.

**2026-12-06: the host refuses a replayed act by its id.** The host waives
the clock check of the act window, so a hub holding an old issuer-signed
granting record could otherwise deliver it again. Keeping every answered
act id closes that without a clock; the list grows by one short line per
act.

**2026-12-06: ratify joins the closed set.** Platform draft 010 relays
Ratify to cli draft 130's `spec ratify`; without a row here it would be
answered `refused unknown-act`. It is a granting act verified as R-5 says.

**2026-12-06: a new store epoch resets the generation comparison.**
Platform draft 008 B-7 adds `storeEpoch` to the acknowledgement, minted at
hub start and never stored, because a restored hub can serve a generation
lower than one this host applied. Section 3.4 rule 7 applies the directives
served under a new epoch as they are; within one epoch nothing changes.

**2026-12-05: `F-03` is not touched.** The host verifies signatures made by
the release workflow and by the person; this product signs nothing.

**2026-12-06 (owner's decision): the issuer root pin is a public file named
at `host login`.** Former section 6 item 9. Section 3.2 rule 7 takes the
platform issuer's root set from a file the person names with
`--issuer-root`, under spec 036's independent-pin rule, so a hub or a cell
that lies cannot choose the root its own acts are checked under. Compiling
the root into the release was the alternative; it would tie every cell to
one build and make a root rotation a release.

**2026-12-06 (owner's decisions, platform draft 009 section 5): hold needs
no passkey, and the operator string is printable ASCII only.** Hold stays a
withdrawing act here (section 3.6). The host applies platform draft 009's
operator bound to a relayed act before it invokes anything (rule 1), as
that draft requires of a host.

**2026-12-09 (owner's decision): `F-01` is lifted for host mode.** Former
section 6 item 1. The owner took the recommendation, at this spec's
ratification as ruling R4 placed it. The founding record's section 5 and spec
001 section 5 carry the entry of 2026-12-09: `F-01` is lifted for the host's
device grant, the heartbeat that registers and reports, retire, and receiving
and answering the relayed acts of section 3.6, against one named cell, and for
nothing that dispatches.

**2026-12-09 (owner's decision): granting acts are refused before platform 009
exists.** Former section 6 item 2. The owner took the recommendation: a
granting act is refused `signature-unavailable`, so host mode first ships able
to report, pause, stop, hold and deny only. Once platform 009 is built, an act
at assurance `idp` runs (owner ruling R5). Whether some kinds should require
`passkey` is not decided here; section 3.6 rule 4 states the refusal that
would follow.

**2026-12-09 (owner's decision): the worker holds the enrolling person's
token.** Former section 6 item 3. The owner took the recommendation: the
worker's credential is the enrolling person's device-grant token, bound to the
host id. A host service principal stays open with spec 038 section 4 (platform
`P-08`).

**2026-12-09 (owner's decision): no update while an attempt is live.** Former
section 6 item 4. The owner took the recommendation: the worker refuses
`runs-live` while any attempt on the host is live, as it does for open
questions, so no run spans two versions.

**2026-12-09 (owner's decision): the phone sees a held call's tool name and
digest only.** Former section 6 item 5. The owner took the recommendation: the
input of a held call is shown at a desk, because sending held input text to
the hub would put repository content in the cell.

**2026-12-09 (owner's decision): the updater key stays compiled in for the
first release.** Former section 6 item 6. The owner took the recommendation:
the compiled-in updater key is kept for the first release and is rooted in the
offline root set when the spec 035 ceremony is done, rotated by the procedure
in the prototype's `docs/release.md`.

**2026-12-09 (owner's decision): the distribution and release spec is drafted
next.** Former section 6 item 7. The owner took the recommendation:
`175-distribution-and-host-service` (founding row AG) is drafted next, moving the
prototype's release workflow, so this spec's update path has a channel to
read. The draft is its own change and its own ratification.

**2026-12-09 (owner's decision): a project's `RepositoryId` comes from its
hosted declaration.** Former section 6 item 10. The owner took the
recommendation: section 3.5 keeps reading it from the project's committed
`.statecraft/hosted.json`, and spec 038 is to gain a `--json` read of the
declaration so the worker parses no file. A project with no known id reports
it absent and every act for it is refused `project-unknown`.

**2026-12-19 (implementation): the human-act check lives in the envelope
crate.** Section 3.6 rule 4's check is in spec 005's `statecraft-envelope`,
because it is pure verification, like the decision bundle reader there, and
cli draft 130's `spec ratify --act` needs it too. Its `passkey` module does
platform draft 009 section 3.10 step 3 for ES256, EdDSA, PS256 and RS256 with
`ring` 0.17.14, a new direct dependency (spec 130 section 5, 2026-12-10,
bullet 2; spec 044), and gives the platform's pinned vector (its main
cab5b114) its words. A failed step is answered `signature-invalid` (rule 4,
section 3.13), not the cell's per-step word, which `Refusal::step()` keeps.
The host stores no sign count, so step 5's comparison is the cell's.

**2026-12-19 (implementation): the host directory, one hub, and only what a
verb answers.** It holds `enrolment.json` (the origin, and the person by the
token's `email` or `sub`, for display), `issuer-root.json`, `worker.lock` and
`worker.json`, each owner-only. A pin is a version 2 or 3 root set that
verifies; a version 1 set is refused `issuer-root-invalid`. A login naming
another origin while enrolled is refused, exit 2; one without `--issuer-root`
deletes an earlier pin. `host logout` keeps the host id, the machine's. A host
or delivery id reaches a path only when it is a UUID, and a reason that is not
one word of `a-z`, `0-9` and `-` is sent as `invalid-reason`. The host's
credentials are a store at a named directory: section 3.3 rule 3's grants
share no file. A member no verb answers yet (a lane's `spec`, an attempt's
start time, a question's input digest, the halt head until 2026-12-22,
`providers`) is `absent` or omitted, never invented. Applying a generation is
keeping it in `directives.json`; admission reading it is cli draft 120's.

**2026-12-19 (implementation): the update channel, and `host status --json`.**
Manifest, address and `.sig` follow draft spec 175; team, identifiers and
`update-verify` are the prototype's. Until 175 signs the manifest the
archive's updater signature is the one trust check; with no updater key yet,
all are refused `bad-signature`. An apply whose re-verified archive no longer
has the staged digest is refused `staged-changed`. `ureq` and `semver` join
`statecraft-host` at locked versions (spec 044). A relayed `host.update`
applies, its `ok` sent before exit; no delivery carries `check update` yet.
Rule 6 names no members; the output contract is spec 007's `report`, exit 0:
`enrolled` (boolean); `hub`, `hostId`, `person`, `issuerRoot` (origin, id,
person, pin digest); `workerRunning` (`"yes"`, `"no"`, `"unknown"`);
`lastContact` (Unix seconds); `appliedGeneration` (number); `update`, as the
heartbeat sends it: `staged` (`version`, `release`, `sha256`, `verifiedAt`, or
`refused`) and `last` (`updates/last.json`). An absent value is `"none"`,
never omitted; with no host directory the report is exactly `enrolled` false,
`hub` and `hostId` `"none"`. Unreadable is `config`, exit 2.

**2026-12-19 (implementation): relayed acts before cli draft 126.** An act id
is appended to `acts-answered` before any other check. Until the verbs take
`--expect-*`, an act that needs them is refused `expectation-unsupported`,
since `halt` would read them as its reason (superseded 2026-12-22). Another
cell's act is refused `cell-mismatch`. A ratify act's file, owner-only
`acts/<id>.json`, is cli draft 130's form with its record.

**2026-12-22 (implementation): a relayed act carries its expected state.**
Spec 126 is built: rule 3's operands are always passed as the act or the body
carries them, and `expectation-unsupported` is gone. A `null` `halt.head` is
sent as `none`; an answer without the member leaves it `absent`.

**2026-12-22 (owner's decision): the halt head is bare hex on both hops.** By
the owner's decision of 2026-12-22, as section 3.5 says. Any other head is
sent as `absent`, and in an act is refused `expectation-missing`.

**2026-12-22 (implementation): the host state has a fixture.** The host
crate's `testdata/host-state-v1.json` holds named cases the worker's own code
writes, for the platform's reader, spec 171's `lastInputAt` included.

## 6. Open for the owner

The owner answered items 1 to 7 and 10 at ratification on 2026-12-09, each
as recommended, and item 9 on 2026-12-06; section 5 records each. Item 8
stays deferred under ruling R2, and no behaviour of this spec depends on it.

1. **Lift `F-01` for host mode** Closed by the owner on 2026-12-09 (section
   5): `F-01` is lifted for host mode against one named cell, and for nothing
   that dispatches. Kept as a numbered entry so later references stay stable.
2. **Granting acts before platform 009 exists.** Closed by the owner on
   2026-12-09 (section 5): granting acts are refused `signature-unavailable`
   until platform 009 exists. Kept as a numbered entry so later references
   stay stable.
3. **Whose credential the worker holds.** Closed by the owner on 2026-12-09
   (section 5): the worker holds the enrolling person's device-grant token,
   bound to the host id. Kept as a numbered entry so later references stay
   stable.
4. **Live attempts during an update.** Closed by the owner on 2026-12-09
   (section 5): the worker refuses an update `runs-live` while any attempt on
   the host is live. Kept as a numbered entry so later references stay stable.
5. **What the phone sees of a held call.** Closed by the owner on 2026-12-09
   (section 5): the phone sees the tool name and a digest only. Kept as a
   numbered entry so later references stay stable.
6. **The updater key's root.** Closed by the owner on 2026-12-09 (section 5):
   the compiled-in updater key is kept for the first release. Kept as a
   numbered entry so later references stay stable.
7. **The bundle and release workflow in this repository.** Closed by the owner
   on 2026-12-09 (section 5): `175-distribution-and-host-service` (founding row AG)
   is drafted next. Kept as a numbered entry so later references stay stable.
8. **Which surfaces may dispatch through the hub.** The canvas makes
   dispatch desk-only and the phone a surface that authors nothing; the
   prototype seat let the phone start work (`POST /v1/owner/commands`,
   `start`). Option (a): admit a relayed dispatch only when its act records
   that it was authored at a desk, which needs an authoring-surface member
   in platform draft 009's act bytes. Option (b): admit it from any surface
   whose person holds `repository(operator)`. Either also needs platform
   `F-02` lifted and platform draft 008 B-12 amended. The owner deferred
   this direction on 2026-12-05 (ruling R2), so no recommendation is made
   here, and this spec's behaviour does not depend on the answer: every
   relayed dispatch is refused `dispatch-not-admitted` (section 3.7) until a
   later spec admits one.
9. **Where the host's issuer root pin comes from.** Closed by the owner on
   2026-12-06 (section 5): a public pin file named at `host login` (section
   3.2 rule 7). Kept as a numbered entry so later references stay stable.
10. **How a host learns a project's `RepositoryId`.** Closed by the owner on
    2026-12-09 (section 5): the host reads a project's `RepositoryId` from its
    committed `.statecraft/hosted.json`. Kept as a numbered entry so later
    references stay stable.
