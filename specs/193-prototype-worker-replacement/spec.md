---
id: "193-prototype-worker-replacement"
title: "What the prototype's host worker does that host run does not, who owns each part, and what must hold before that worker is removed"
status: approved
implementation: in-progress
created: "2026-12-24"
summary: >
  The owner decided on 2026-12-24 that the prototype's host worker is replaced
  by this product's host mode, and its hub by the platform. The two workers are
  not the same thing: the prototype drives interactive tmux sessions, and host
  mode reports and steers judged runs. This spec lists the differences, names
  the spec that owns each or says that none does, states what must hold before
  the old worker is removed from a host, and puts the open choices to the
  owner. It amends specs 121 and 175 in one place: host run and host service
  enable refuse while the prototype's worker is there. Every other build it
  names is another spec's.
amends:
  - "121-host-mode-and-hub-login"
  - "175-distribution-and-host-service"
extends:
  # Section 3.6: where the prototype's worker is looked for.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # Section 3.6: host run and host service enable refuse.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "039-local-cockpit-authority"
  - "119-signed-owner-exception"
  - "121-host-mode-and-hub-login"
  - "129-inbox-publisher"
  - "169-github-app-identities"
  - "175-distribution-and-host-service"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The prototype's worker is removed from a host only when every condition of section 3.4 holds for that host."
    anchor: "3-4-before-the-old-worker-is-removed"
  - id: "R-2"
    kind: requirement
    text: "host run and host service enable refuse prototype-worker-present, exit 2, while the prototype's worker runs on this host or its login item is registered, and also when that cannot be told."
    anchor: "3-6-the-refusal"
  - id: "I-1"
    kind: invariant
    text: "This spec admits no act and lifts no founding deferral, and the refusal of section 3.6 stops, unregisters and deletes nothing of the prototype's."
    anchor: "3-6-the-refusal"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.6's table gives the result that row names, against a stand-in socket and a stand-in answer for the login item."
    anchor: "3-6-the-refusal"
    inputs:
      - "specs/121-host-mode-and-hub-login/spec.md"
      - "specs/175-distribution-and-host-service/spec.md"
---

# 193: Replacing the prototype's host worker

## 1. Purpose

Spec 121 names the ungoverned prototype as prior art and took some of its
parts: a worker that only dials out, a closed command set, and an update
verified on the host. On 2026-12-24 the owner decided that the prototype's
worker is replaced by `statecraft-cli host run`, and its hub by the platform.

That repository asks when the old worker is removed, and what its replacement
must do first. This spec answers for the worker. The hub is the platform's.

The main difference is what a worker is for:

- The prototype's worker drives **interactive sessions**: an agent in a `tmux`
  pane that a person starts, watches, types into and stops, from the desk or
  the phone.
- `host run` reports and steers **judged runs**: a session under a work order,
  with acceptance and review. Spec 121 section 3.9 separates the two kinds and
  leaves panes to a later spec, which nobody has written.

So finishing host mode as specified does not by itself replace the old worker.

## 2. Territory

Mostly prose. The one behavior is section 3.6's refusal, in
`crates/statecraft-host/` and `crates/statecraft-cli/`; no unit is claimed, and
the implementing change declares an `extends` edge on each crate. Every other
build named here belongs to the spec named beside it. This spec admits no
relayed act and lifts no founding deferral.

The prototype was read on 2026-12-24 at version 0.5.0, this repository at
`f07dc734` and later. "Built" means that the code is on `main`; it does not
mean that the spec is complete.

## 3. Behavior

### 3.1 What host run does already, or is specified to do

| The prototype's worker | Here | State here |
|---|---|---|
| Dials out only; opens no port | Spec 121 section 3.4 | built |
| Holds a hub-minted token bound to its host id | The person's device sign-in (spec 121 section 3.3); draft 149 moves it to the host's own key | built; 149 is a draft |
| Heartbeat with host, version and period | Spec 121 section 3.5 | built; `doctor` and `quota` are sent empty |
| Refuses a host directory others can read | Spec 121 section 3.3 | built |
| Runs each command once, from a kept record | Act ids kept for ever, and answered once (specs 121, 189) | built |
| Backs off while the hub is away | Spec 121 section 3.4 | built |
| A question's allow or deny from the phone | For a judged run: specs 121, 129, 188 | built; see section 3.2 for sessions |
| Says whether a person is at the machine | The time of the last input, and the platform decides (spec 171) | built; the screen lock is not read |
| A push setting per host: auto, always, never | Draft spec 181 | draft |
| Finds, verifies, stages and applies an approved update | Spec 121 section 3.8 | built; no key is compiled in, so every update is refused |
| Runs as a login item, from one signed bundle | Spec 175 | rules built; no verb, no bundle; the identity and the key it names do not exist yet |
| `status` | `host status` (spec 121) | built |
| Stops cleanly for a supervisor | Spec 176 | built |

Two smaller differences follow from the design and need no build:

- The old worker holds a request open for commands, so an act arrives at once.
  Here an act arrives with the next heartbeat, 15 seconds by default.
- The old update waits while a question is open. Here it also waits while a
  run is live, since a run belongs to the worker's child.

### 3.2 What host run does not do

| # | The prototype's worker | Owner here |
|---|---|---|
| G-1 | Starts an interactive session of Claude Code or Codex in a named project, from the phone | none. Spec 121 section 3.7 refuses any relayed start, and its section 6 item 8 is deferred |
| G-2 | Lists the sessions it started, with project, mode, origin, last activity and whether the agent still runs | none: the panes spec that spec 121 section 3.11 leaves to later |
| G-3 | Sends the last lines of each session's screen to the hub | none; it departs from spec 121's decision that held input stays on the host |
| G-4 | Types text into a session, and presses keys from a closed list, only on the screen the person saw | none. Spec 121 section 3.6 rule 5 relays no text |
| G-5 | Stops a session from the phone | none; spec 121's stop acts on a run |
| G-6 | Bridges a session's permission question to the phone, through the agent's own hook, and falls back to the terminal when nobody answers | none. Draft spec 180 section 4 leaves it to the panes spec |
| G-7 | Answers a single-choice question, and allows a tool for the rest of the session | none; a judged run has allow once and deny only (spec 080) |
| G-8 | Tells the phone that a session waits or finished its turn, and withdraws that when the session goes on | none for sessions; spec 129 does it for runs |
| G-9 | Lets the phone's passkey sign a pull request's reserved act, then verifies it, posts it and approves the exception | specs 119 and 141 verify such a signature and none makes one from the phone. Spec 169 and draft 172 replace the route by a courier the platform runs |
| G-10 | Reports which agent programs are installed, with versions | spec 121's `providers`, sent `absent` until a verb answers it |
| G-11 | Lists the repositories under a folder the person named, registered or not | none by design: spec 121 reports registered projects |

G-1 to G-8 are one subject, the interactive session. G-3 and G-4 are the parts
that conflict with decisions already recorded here.

### 3.3 The two workers on one host

They cannot run side by side on one host. From version 0.5 the prototype uses the
host directory of spec 121 section 3.1, and in it the same host id and the same `updates/` paths, where
each writes its own form of `state.json` and `last.json`. The old worker does
not take the lock of spec 121 section 3.4. Both name the same worker identifier
for their login item (spec 175 section 3.3 and its section 6 item 4).

Version 0.4 shares none of this. Its directory is `~/.statecraft-seat/` and its
launchd label is `ing.statecraft.seat-worker`. No file clashes, but one person
then has two workers on one host, so section 3.6 looks for this form too. A
move from 0.4 to 0.5 leaves `~/.statecraft-seat` as a link to the host
directory.

They also report to different hubs, so a host moves in one step: the old login
item is unregistered and the old worker has ended, `updates/` is set aside,
then `host login` and `host service enable`. The host id stays, as spec 127
records. Interactive sessions belong to `tmux` and outlive the old worker, but
their questions then reach nobody's phone.

**The old updater cannot make this move as things stand.** It reads its own
channel and its own manifest form, and takes only a version higher than its
own. The manifest of spec 175 section 3.2 has another form and another address,
and this repository's version is lower. So the first bundle is installed by
hand on each host (section 6 item 5).

### 3.4 Before the old worker is removed

"Removed" means from a host. Its code can go when no host runs it, and the old
hub when no old worker or page needs it.

| # | Must hold | Whose |
|---|---|---|
| C-1 | The platform serves the host routes, the inbox, the phone page and its pushes for this host's person | the platform |
| C-2 | `host login` has completed against the platform with an issuer root pinned, and a relayed allow, a deny, a pause and a resume have each been executed on a real host | specs 121, 188, 189 |
| C-3 | Spec 175's signed bundle exists and `host service enable` works from it | spec 175; the owner's certificate and key |
| C-4 | An update has been staged, approved and applied on a real host, the new worker coming back | specs 121, 175, 185 |
| C-5 | Section 3.6's refusal is built | this spec |
| C-6 | At the desk, a person can start, list, watch and stop an interactive session on that host, and the phone can answer its questions and stop it | a panes spec, not yet drafted |

C-6 is the owner's answer to section 6 items 1 and 2. Signing a reserved act
from the phone is no condition (item 4).

### 3.5 What a panes spec would need first

1. **Authority.** Spec 039 section 3.1 excludes interactive terminals from the
   one interface it admits. A panes spec needs that exclusion amended, for the
   desk.
2. **Its own records.** A session has no run, so an answer from the phone has
   no run or attempt to name. The act kinds of the platform's draft 009 would
   need one for a session.
3. **A separate hook path.** The prototype injects hooks per session and edits
   no user file. This product's harness hooks (spec 002) have their own
   contracts, and a session must not satisfy one by accident.

### 3.6 The refusal

Before `host run` takes its lock, and after the last precondition of `host
service enable` (spec 175 section 3.4), the verb looks for the prototype's
worker, on macOS only, in both forms of section 3.3:

| Found | Result |
|---|---|
| `worker.sock` in the host directory or in `~/.statecraft-seat/` takes a connection | refused `prototype-worker-present`, exit 2, saying how to stop it |
| The system reports a login item under the worker identifier that is not this bundle's, or any under `ing.statecraft.seat-worker` | the same |
| Any of these cannot be told | the same, saying that it could not be told |
| No such socket, or one that refuses the connection because nothing listens, and no such login item | the verb goes on |

The verb closes the connection without sending a byte. It stops, unregisters
and deletes nothing of the prototype's: the person does that. The check is a
guard against a mistake and not a lock: an old worker started afterwards is not
noticed until the next start here.

## 4. Out of scope

- The hub, its page, its pushes and its data: the platform's.
- Building anything in section 3.2, and the panes spec itself.
- Linux: the prototype runs on macOS only.
- Moving the prototype's records: its questions and command history are not
  evidence and are not imported.
- Which of the prototype's crates its own repository deletes, and in what
  order.

## 5. Resolved decisions

**2026-12-24 (owner's decision): the prototype's worker is replaced by this
product's host mode, and its hub by the platform.** The decision says what
replaces what. It does not say when.

**2026-12-24 (owner's decision, "items 1 to 6: as recommended").**

- *Item 1:* interactive sessions are a condition (C-6).
- *Item 2:* the phone answers a session's questions and stops it, and nothing
  else. Starting one and typing into it from the phone end with the old worker.
- *Item 3:* a session's screen does not leave the host. The phone sees that a
  session waits, and the tool's name.
- *Item 4:* signing a reserved act from the phone is not a condition. There is
  a time with no signing from the phone.
- *Item 5:* the first bundle is installed by hand, once per host.
- *Item 6:* the tray's code moves here, only what draft 180 covers, once spec
  175's bundle can carry it. This closes draft 180 section 6 item 1. Spec 175
  item 7 decided a bundle with no window, and spec 039 defers every interface
  but the cockpit: the change that moves the code has to have both changed by
  the owner first, and this answer changes neither.

**2026-12-25: the refusal also looks for version 0.4.** This spec was drafted
from version 0.5.0. A host was then found running 0.4.1, whose directory and
label section 3.6's tests did not cover, so the refusal would have passed over a
running prototype. Sections 3.3 and 3.6 now name both forms. No answer in this
section changes.

**2026-12-25 (implementation): how section 3.6 reads a login item.**

- *Loaded:* both bundles' items have the same identifier and program path, so
  the arguments tell them apart. This bundle's item is the one launchd prints
  with exactly a program, `host` and `run`. Unreadable arguments cannot be
  told. Any item under `ing.statecraft.seat-worker` is the prototype's.
- *Not loaded:* a file named for either label in `~/Library/LaunchAgents/` is
  an item, since it starts at the next login. With no such file and no
  `/Applications/Statecraft.app`, there is none.
- *Not loaded, and that application is installed:* it cannot be told, because
  launchd does not tell of an item that is switched off or waits for approval.
  On such a Mac a hand-started `host run` is refused, and so is `host service
  enable`.
- The refusal names `statecraft-host-worker retire`, the prototype's own
  command, and runs nothing.

## 6. Open for the owner

Items 1 to 6 are answered in section 5, each as recommended, and kept as
written. Item 7 is open, and is for the change that builds macOS registration.

1. **Interactive sessions: are they a condition?**
   (a) Yes: the old worker stays on a host until a panes spec gives that host
   start, list, watch and stop at the desk. (b) No: it goes when C-1 to C-5
   hold, and interactive sessions are then plain `tmux` until a panes spec.
   Recommendation: (a). Sessions are what the old worker is used for, and
   spec 121 already names a panes spec as coming.
   Consequence: with (a), a panes spec is drafted next and needs the authority
   of section 3.5; with (b), the replacement is sooner and G-1 to G-8 are lost
   until then.

2. **What the phone may do to a session.**
   (a) Answer its questions and stop it; nothing else. (b) Also start one and
   type into it, as the prototype does. (c) Nothing.
   Recommendation: (a). It is the canvas's rule that the phone decides and does
   not author, and spec 121 relays no text.
   Consequence: with (a), starting and typing from the phone end with the old
   worker. With (b), spec 121 section 3.6 rule 5 and its deferred item 8 have to
   be decided first, and a compromised hub could then author work. With (c), an
   unanswered question waits at the desk.

3. **Whether a session's screen leaves the host.**
   (a) No: the phone sees that a session waits, and the tool's name. (b) Yes,
   its last lines, redacted, as the prototype does.
   Recommendation: (a), the rule spec 121 has for a held call: screen text can
   hold repository content.
   Consequence: with (a), a person decides from the phone with less in view,
   and goes to the desk when that is not enough.

4. **Signing a reserved act from the phone.**
   (a) Not a condition: the owner signs at the desk (spec 119) until spec 169's
   route works. (b) A condition: the old worker stays on one host until then.
   Recommendation: (a). Desk signing works today, and one host kept back would
   keep the whole old hub running.
   Consequence: with (a), there is a time with no signing from the phone.

5. **How the first bundle reaches a host.**
   (a) By hand, once per host. (b) Through the old updater, by a last prototype
   release that carries this product's bundle.
   Recommendation: (a). The host needs a person at it anyway, for `host login`
   and for the confirmation of `host service enable`.
   Consequence: with (a), spec 175 section 6 item 3's reason for keeping the
   prototype's updater key falls away, and a new key costs no extra step. That
   item stays open there.

6. **Where the tray's code lives.** This is draft spec 180 section 6 item 1,
   still open there; an answer here closes it there. What moving costs:

   | Cost | Measured on 2026-12-24 |
   |---|---|
   | Code of the whole app | about 1,800 lines of Rust and 2,100 of TypeScript, tests included, and about 2,300 lines of shared Rust under it, tests left out |
   | Code draft 180 covers | about a third of that: the host panel, start and stop, and the reading of this binary's answers |
   | Packages | about 230 that this repository's lock file does not hold, on 178 |
   | Licences | five packages under MPL-2.0, which `deny.toml` refuses today: an exception for each is the owner's |
   | Tools | Node and a second lock file, with its own supply-chain check, and a macOS build in CI |
   | Authority | spec 039 keeps every interface but the cockpit deferred, so a tray needs its own exception |

   (a) It moves, and only what draft 180 covers, once spec 175's bundle can
   carry it. (b) It stays in the prototype's repository, outside this gate.
   (c) It moves now, whole.
   Recommendation: (a), as draft 180 has it. The sessions and projects views
   wait for the panes spec, so nothing without a spec comes in.
   Consequence: with (a), spec 175's bundle gains a window it was decided not
   to have (its item 7), which has to be reopened. With (b), the bundle needs
   a second repository's build in the job that signs.

7. **An installed application whose item is not loaded.** Section 3.6 refuses,
   because it cannot be told whether the prototype's item is switched off or
   waits for approval.
   (a) Ask `SMAppService`, which can tell the two bundles' items apart, and go
   on when it answers that none is registered. (b) Keep refusing.
   Recommendation: (a). With (b), the first `host service enable` from the
   installed application is always refused.
   Consequence: with (a), the answer comes from the change that registers
   through `SMAppService`; until then the refusal stands.

## Verification

Each condition of section 3.4 other than C-5 is verified by the spec named
beside it. The test is written by the implementing change.

In that test, the case that closes a listener and the one that starts the
binary take turns: on macOS a child started while a socket is being made can
inherit it and keep it answering.

```verify:cli
cargo test -p statecraft-cli --locked --test host_prototype_worker
```
