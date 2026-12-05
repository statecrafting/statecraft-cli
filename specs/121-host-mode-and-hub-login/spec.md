---
id: "121-host-mode-and-hub-login"
title: "A host logs in to the hub in the platform cell, and in host mode reports itself, executes relayed decisions through the existing verbs, and applies an update the owner approved"
status: draft
implementation: pending
created: "2026-12-05"
summary: >
  Amends specs 006 and 039. A host enrols with the hub in the platform cell
  through spec 038's device grant and, in host mode, runs one worker that
  heartbeats, reports runs, questions and versions, pulls desk-authored
  dispatch, and executes a closed set of relayed decisions through the
  existing verbs as the person who decided. Granting acts need a verified
  human-act signature; withdrawing acts do not. The worker is a per-user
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
obligations:
  - id: "R-1"
    kind: requirement
    text: "host login --hub <origin> obtains a credential through spec 038's device grant and discovery rules, against one named cell, and stores it owner-only under the host directory, separate from any project's spec 038 credential; no token reaches any output, record or repository."
    anchor: "3-2-logging-in-to-the-hub"
  - id: "R-2"
    kind: requirement
    text: "host run is one process per host user that dials only the enrolled hub, listens on no port, executes nothing of its own, and reaches every effect by invoking an existing verb of this binary as a child it does not detach; when it exits, each child ends under that verb's own supervision and recovery contract."
    anchor: "3-4-the-worker"
  - id: "R-3"
    kind: requirement
    text: "Each heartbeat reports the host id, the binary version, the registered projects, live attempts, open questions, halt state and the staged update, read only through the verbs' --json answers; a fact the host cannot read is reported absent with the reason, never inferred."
    anchor: "3-5-what-the-host-reports"
  - id: "R-4"
    kind: requirement
    text: "The host executes only the closed set of relayed acts in section 3.6, each mapped to one existing verb invoked with the deciding person as operator and the relayed act's identity in the reason; anything outside the set, or an act the local verb refuses, is answered refused with the verb's own reason."
    anchor: "3-6-relayed-decisions"
  - id: "R-5"
    kind: requirement
    text: "A relayed act that grants authority (allow, land, resume, dispatch, apply update) is executed only when it carries a human-act signature the host verifies against a pinned key set; an act that only withdraws authority (deny, hold, pause, stop) is executed on the hub's authenticated channel alone; a signature the host cannot verify is refused, never downgraded."
    anchor: "3-6-relayed-decisions"
  - id: "R-6"
    kind: requirement
    text: "Dispatch is pulled only when authored at a desk, never from the phone; it is refused while spec 050's dispatch scope is halted, and spec 003 section 3.7's one live attempt per repository is unchanged."
    anchor: "3-7-dispatch-from-the-desk"
  - id: "R-7"
    kind: requirement
    text: "An update is applied only when the host itself verified the staged archive (updater signature, Developer ID team and identifiers, notarization, a strictly newer non-pre-release version), the relayed approval names exactly that version and digest, and no question is open; the swap is two renames on one volume and the previous bundle is kept."
    anchor: "3-8-the-signed-update"
  - id: "V-1"
    kind: verification
    text: "Against a loopback test cell: login stores a credential no output contains; the worker answers each relayed act by invoking the mapped verb with the named operator; an unsigned grant is refused and an unsigned hold or pause is executed; a dispatch while dispatch is halted, a dispatch from the phone and an act outside the set are refused; an update with a wrong digest, a wrong team, an older version or an open question is refused and nothing is swapped."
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
| Work | Choose the host | missing | The facts a desk chooses from (section 3.5) and the refusal when the chosen host cannot run the work (section 3.7). The choice is the desk's interface. |
| Runs | Pause, Esc, Ctrl C, live pane, Wall view | prototype | Pause, resume and stop for judged runs (section 3.6). Esc, Ctrl C, the live pane and the Wall view belong to interactive panes (section 3.9), which this spec does not specify. |

Product direction is the owner's of 2026-11-18 and 2026-11-19 and is taken
as given: the product is Statecraft; a machine that runs agents is a host;
the hub (coordination and phone arbitration) folds into the Statecraft
platform cell and uses the cell's identity, Rahi with rauthy and the role
`statecraft_operator`, with no separate token or passkey store; the Mac half
(app, worker, CLI) belongs to this repository; execution stays on hosts and
the hub only coordinates. The canvas adds that the phone decides and does not
author and that dispatch is desk-only; this draft follows the canvas, and the
owner has yet to rule on both.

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
  its successors). Dispatch is authored there.
- **Phone**: the person's decision surface (platform draft 010). It answers;
  it authors no prompt, no dispatch and no text.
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
statecraft-cli host login --hub <origin>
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
   uses. The scopes are the host scopes platform draft 008 declares; the
   binary carries them as a constant and requests exactly them (section 5,
   2026-12-05). Spec 038's `.statecraft/hosted.json` is not read: a host is
   not a project.
4. After the token is stored, login posts one enrolment request carrying the
   host id, the machine's name, operating system and architecture, and the
   binary version. The hub binds the host id to the person who completed the
   grant. A second login for another person replaces the binding only after
   `host logout`.
5. `host logout` revokes and deletes as spec 038 section 3.3 rule 4 does, and
   also asks the hub to unbind the host id. A running worker sees the
   credential gone at its next request and stops with `logged-out`.
6. `host status` reads only the host directory and answers: the enrolled
   origin, the person, the host id, whether a worker runs, its last contact,
   the staged update and the last update result. It sends no request.

The person who completes the grant must hold `statecraft_operator`. On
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

### 3.5 What the host reports

Every heartbeat, at a period the host chooses (default 15 seconds, sent in
the heartbeat), carries:

| Member | Read from |
|---|---|
| host id, name, OS, architecture | host directory, the operating system |
| binary version | the running binary |
| provider versions | each adapter's most recent startup record (spec 015), where one exists |
| registered projects | `project list --json` (spec 002): names only, never a path |
| live attempts | `run list --json` and `run show --json` (spec 003) per project |
| open questions | `run show --json`, the open question records of spec 080 section 3.4 |
| loop state | `loop show --json` (spec 083) |
| halt state | the halt fold of spec 050, read through the verb's answer |
| staged update | section 3.8: version, digest and verification time, or the refusal |

The worker reads these through the verbs' `--json` answers (spec 006
section 3.4) and parses no record file. A member it cannot read is sent as
absent with a reason word; it is never filled from an earlier heartbeat.
Question text and prompts are not sent. A question is reported by its id,
run, tool name and input digest, which is what the phone decides on; the
held input itself stays on the host (section 6 item 5).

This report is what the desk's "Choose the host" offers. The choice, and
how the hub routes a dispatch to the chosen host, are platform draft 008's
and the desk's.

### 3.6 Relayed decisions

The worker receives acts addressed to its host id as deliveries on each
heartbeat acknowledgement (platform draft 008, section 3.5) and answers
each one exactly once with `ok`, `refused <reason>` or `failed <reason>`.
The set is closed:

| Relayed act | Kind | Verb invoked |
|---|---|---|
| allow once | grants | `run answer <path> <run-id> <question-id> allow <operator> <reason>` (spec 080 section 3.5) |
| deny | withdraws | `run answer <path> <run-id> <question-id> deny <operator> <reason>` |
| land | grants | `review land <path> <run-id> <operator> <reason>` (spec 082) |
| hold | withdraws | `review hold <path> <run-id> <operator> <reason> [--finding <id>]...` (spec 082) |
| pause | withdraws | `halt <path> --scope dispatch <operator> <reason>` (spec 050; platform draft 010 section 3.2) |
| stop | withdraws | `halt <path> <operator> <reason>`, all scopes (spec 050 section 3.4 cancels the live attempt; platform draft 010 section 3.2) |
| resume | grants | `resume <path> [--scope <scope>]... <operator> <reason>` (spec 050) |
| dispatch | grants | section 3.7 |
| check update | neither | section 3.8, fetch only |
| apply update | grants | section 3.8 |

1. **The operator.** `<operator>` is the deciding person's cell username as
   the relayed act names it and, for a granting act, as its signature
   attests. It is never the enrolled person unless that person decided. The
   reason is the person's reason followed by `relayed <act id> from
   <origin>`, so the record alone shows the act was relayed.
2. **The local verb decides.** The worker re-validates nothing the verb
   validates; it passes the verb's refusal back as the answer. `review land`
   still requires an acceptance in force, `run answer` still requires an
   open question, and so on.
3. **Grants need a verified signature.** A granting act is executed only
   when it carries a human-act signature (platform draft 009) over the act's
   canonical bytes, by a key the host's pinned key set holds for the named
   person, made within the act's validity window. A withdrawing act is
   executed on the hub's authenticated channel alone: a compromised hub can
   then only stop work, never start, allow, land or install anything. A
   signature that is present and does not verify is refused
   `signature-invalid`, never executed as if unsigned. Until platform draft
   009 is ratified and built, every granting act is refused
   `signature-unavailable`. Platform 004 A-03 (one issuer key, reviewers
   hold none) is unchanged: this signature is separate from it, and this
   spec only consumes it.
4. **No text is relayed.** Spec 053's `input note` and `input command` are
   not in the set; spec 053 section 3.5's "local only" stands, and nothing
   the phone sends can become text a session reads.
5. **Decision words.** The relayed words are spec 082's `land` and `hold`.
   Platform spec 005 has `approve` and `request-changes`, and its B-8 says a
   decision causes no merge. How the hub records a relayed `land` in the cell
   is platform draft 008's; this spec only executes the local verb, which
   records a decision and publishes nothing (`land open` is a separate verb
   that only a dispatched `loop run` invokes, under `F-02` as read on
   2026-12-03).
6. **The project.** Every act except `check update` and `apply update`,
   which are host-wide, names a registered project by the name the
   heartbeat reported (section 3.5). The worker resolves `<path>` against
   `project list` as section 3.7 rule 1 does for dispatch; an unknown name
   is refused `unknown-project` and nothing is invoked. Run, question and
   finding ids are passed to the verb as relayed, so an id that does not
   belong to that project is the verb's own refusal.

### 3.7 Dispatch from the desk

1. A dispatch names a registered project by name, a spec id, the operator,
   and either `run` with spec 080's work-order choices or `loop run` with
   its bound. The worker resolves the project name against `project list`;
   an unknown name is refused `unknown-project`.
2. It is executed only when its signature (section 3.6 rule 3) records that
   it was authored at a desk. A dispatch whose authoring surface is the
   phone is refused `not-from-desk`, whatever the hub says.
3. Spec 050's `dispatch` scope, which "refuses nothing until one exists", is
   consulted: a halted `dispatch` scope refuses `halted`, naming the
   operator and reason of the halt.
4. Spec 003 section 3.7 is unchanged: one live attempt per repository. A
   dispatch to a repository with a live attempt is answered with the verb's
   own refusal. Lanes are cli draft 120's, and `F-10` stands here.
5. The answer is the child's exit code and its `--json` answer's run id; the
   child's progress is reported by later heartbeats, never streamed.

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
   `update-verify::verify`, moved intact. A host never reports a version
   staged that it has not verified; a refusal is reported by its reason.
3. **Approval.** Only the owner approves an update, on the hub, for one
   version and digest. The relayed `apply update` carries the version, the
   digest and the approval's human-act signature, and no address and no
   file. The host verifies the signature as section 3.6 rule 3 requires
   (this is the host-side check the prototype deferred to graduation, its
   step 5 owner ruling 3).
4. **Apply.** The worker refuses `nothing-staged` or `digest-mismatch`
   unless the act names exactly what it staged; refuses `questions-open`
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
| Hub routes: enrol, unbind, heartbeat, acts delivered on the heartbeat acknowledgement, act result | platform draft 008 |
| The host scopes in the cell's manifest | platform draft 008 |
| Routing a desk dispatch to a chosen host | platform draft 008, and the desk (cli draft 122) |
| The human-act signature, its canonical bytes, its key enrolment and the key set a host pins | platform draft 009 |
| The phone's decision screens and the update inbox item | platform drafts 010 and 011 |
| A `relayed` structured member on `run answer`, `review land`, `review hold`, `halt` and `resume` records, in place of the reason suffix | this spec's implementation, extending specs 080, 082 and 050 |
| A provider executable's version without launching a session | spec 004, or this spec's implementation |
| The macOS bundle, login item and signed release workflow in this repository | the distribution spec spec 039 section 3.3 requires (founding row AG, `032-distribution-and-release`) |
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
  background process stay excluded. `F-01` is lifted for these acts only by
  the owner's ratification, recorded in the founding record as spec 038's
  was (section 6 item 1).
- **Spec 006** gains the `host` verb group: `host login`, `host logout`,
  `host status` and `host run`. `host` is not otherwise a verb.

### 3.13 Observable negative cases

| Case | Required result |
|---|---|
| `--hub` with a path, userinfo or non-loopback `http` | Usage refusal, exit 3; nothing sent. |
| Host directory or `credentials/` readable by group or others | The worker refuses to start. |
| A second worker for the same user | Refused `worker-running`. |
| Any output of any `host` verb | Contains no token bytes. |
| A relayed act outside section 3.6's set | Answered `refused unknown-act`; nothing invoked. |
| A relayed act naming a project not in `project list` | `refused unknown-project`; nothing invoked. |
| A relayed `land`, `hold` or `allow once` naming a run or question id the project does not hold | The verb's own refusal, passed back. |
| A granting act with no signature | `refused signature-unavailable`. |
| A granting act whose signature does not verify | `refused signature-invalid`. |
| `hold`, `deny` or `pause` with no signature | Executed; the record names the relay. |
| `land` on a run whose acceptance is not `accepted` | The verb's own refusal, passed back. |
| A dispatch authored on the phone | `refused not-from-desk`. |
| A dispatch while `dispatch` is halted | `refused halted`, naming the halt. |
| A dispatch to a repository with a live attempt | The verb's `live-attempt` refusal. |
| Apply update naming another digest | `refused digest-mismatch`; nothing swapped. |
| A staged archive signed by another team, not notarized, or not newer | Not staged; the refusal reason is reported. |
| Apply update while a question is open | `refused questions-open`; asked again by the hub later. |
| Hub unreachable | Local verbs unaffected; nothing executed from an offline queue. |

## 4. Out of scope

- The hub, its routes, its storage, and how it records relayed acts as
  platform evidence and review decisions (platform draft 008).
- The human-act signature scheme (platform draft 009). This spec only
  requires one before executing a granting act.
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
the safe direction always available.

**2026-12-05: the operator is the person who decided.** Spec 106 requires
every step to name its operator. The enrolled person runs the worker; the
deciding person made the act, and the record must say who.

**2026-12-05: the seam between panes and runs** (section 3.9) is settled
as the owner's recommended split, because it decides what a relayed act may
reach.

**2026-12-05: `F-03` is not touched.** The host verifies signatures made by
the release workflow and by the person; this product signs nothing.

## 6. Open for the owner

These questions are not decided. Each is answered by the owner at
ratification; until then the recommendation is a proposal, not a rule of this
spec.

1. **Lift `F-01` for host mode.** Ratification would lift it for enrolment,
   heartbeat, the relayed acts of section 3.6 and dispatch, against one
   named cell. Recommendation: lift it, recorded in the founding record as
   on 2026-10-12.
2. **Granting acts before platform 009 exists.** Recommendation: refuse
   them (`signature-unavailable`), so host mode first ships able to report,
   pause, stop, hold and deny only. The alternative is the prototype's
   hub-enforced approval, which owner ruling 3 of step 5 accepted only until
   graduation.
3. **Whose credential the worker holds.** Recommendation: the enrolling
   person's device-grant token, bound to the host id, as here. Spec 038
   section 4 left runner identities and service principals open (platform
   `P-08`); a host service principal is the alternative.
4. **Live attempts during an update.** Recommendation: the worker refuses
   `runs-live` while any attempt on the host is live, as it does for open
   questions, so no run spans two versions.
5. **What the phone sees of a held call.** Recommendation: the tool name and
   a digest only, with the input shown at a desk; sending held input text to
   the hub would put repository content in the cell.
6. **The updater key's root.** Spec 039 section 3.3 ties production signing
   to the spec 035 ceremony. Recommendation: keep the compiled-in updater
   key for the first release, and root it in the offline root set when the
   ceremony is done, rotated by the procedure in the prototype's
   `docs/release.md`.
7. **The bundle and release workflow in this repository.** Recommendation:
   draft `032-distribution-and-release` (founding row AG) next, moving the
   prototype's release workflow, so this spec's update path has a channel to
   read.
8. **Desk dispatch through the hub.** Platform draft 008 B-12 says no
   delivery kind starts work, and its open item 3 keeps any delivery that
   starts work under platform `F-02`. Section 3.7 here needs the opposite
   for desk-authored dispatch. Recommendation: keep section 3.7, and have
   the owner decide it together with platform draft 008 item 3; until both
   agree, a relayed `dispatch` is refused `dispatch-not-admitted` and
   dispatch stays at the desk's own `run` and `loop run`.
