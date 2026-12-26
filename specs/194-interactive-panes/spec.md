---
id: "194-interactive-panes"
title: "Interactive panes: a person starts, lists, watches and stops an agent's terminal session at the desk, and the phone may answer its permission question or stop it, and nothing else"
status: approved
implementation: in-progress
created: "2026-12-25"
summary: >
  Spec 121 section 3.9 separates interactive panes from judged runs and leaves
  panes to a later spec, and spec 193 makes them a condition before the
  prototype's worker is removed. This spec adds a pane verb group over tmux: a
  person starts Claude Code or Codex in a registered project, lists the panes,
  attaches to one and stops it. While the worker runs, a pane's permission
  question may also be allowed once or denied from the phone, and a pane may be
  stopped from it. The phone starts nothing and types nothing, and no screen
  text leaves the host. A pane is never a run: it has no record, acceptance or
  review.
amends:
  - "039-local-cockpit-authority"
  - "121-host-mode-and-hub-login"
  - "129-inbox-publisher"
  - "006-command-surface"
extends:
  # Section 3.3: the pane list and what starts and stops one.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # Section 3.2: each tool's own arguments for ask mode and for --bypass.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  - { spec: "055-codex-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-codex/" }, nature: additive }
  # Sections 3.2 and 3.3: the pane verbs.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "004-execution-adapter"
  - "006-command-surface"
  - "039-local-cockpit-authority"
  - "121-host-mode-and-hub-login"
  - "129-inbox-publisher"
  - "188-relayed-act-binds-signed-state"
  - "193-prototype-worker-replacement"
obligations:
  - id: "R-1"
    kind: requirement
    text: "pane start starts one tmux session in a registered project, running the named tool in ask mode unless --bypass is given, passing every value as one argument, and answers its pane id only after the session is listed."
    anchor: "3-2-starting"
  - id: "R-2"
    kind: requirement
    text: "pane list, attach, show and stop act only on a session that carries this product's pane id, matched exactly; any other session is not listed and is refused pane-unknown."
    anchor: "3-3-listing-watching-stopping"
  - id: "R-3"
    kind: requirement
    text: "A pane's permission hook answers allow or deny only when the worker returns a decision for that very question from an executed relayed act; in every other case it prints nothing, and the tool's own prompt in the terminal decides."
    anchor: "3-5-the-permission-question"
  - id: "R-4"
    kind: requirement
    text: "The host executes two relayed acts on a pane, one that answers a question and one that stops the pane, each naming this host and the pane; an allow also names the question, the tool and the input digest from its signed subject and verifies at assurance passkey."
    anchor: "3-6-what-the-phone-may-do"
  - id: "I-1"
    kind: invariant
    text: "No relayed act starts a pane, sends a key or carries text to one, and no verb of this group answers a pane's question at the desk."
    anchor: "3-6-what-the-phone-may-do"
  - id: "I-2"
    kind: invariant
    text: "A pane's screen, its question's input, its title and any filesystem path never leave the host."
    anchor: "3-7-what-leaves-the-host"
  - id: "I-3"
    kind: invariant
    text: "A pane creates no run, attempt, receipt, acceptance, review or delivery record, and nothing reads one as evidence."
    anchor: "3-1-a-pane-is-not-a-run"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.9's table gives the result that row names, against a stand-in tool and a tmux server of the test's own."
    anchor: "3-9-scenarios"
    inputs:
      - "specs/121-host-mode-and-hub-login/spec.md"
      - "specs/193-prototype-worker-replacement/spec.md"
---

# 194: Interactive panes

## 1. Purpose

A person also works with an agent directly, in a terminal, outside any work
order. The prototype's worker serves that today; spec 193 section 3.2 lists
what it does (G-1 to G-8), and the owner has decided what is kept: start, list,
watch and stop at the desk; answer a question and stop from the phone; no
screen text off the host.

## 2. Territory

The `pane` verbs in `crates/statecraft-cli/`; the pane list, the question
socket and the two relayed acts in `crates/statecraft-host/`; each tool's
arguments and hook text in its own adapter crate, since no other crate names a
provider. No unit is claimed. The implementing change declares its `extends`
edges.

The two act kinds, and an inbox item for a pane's question, are the platform's
to define. Until it has them, sections 3.6 and 3.7 are not built, and the desk
part stands alone.

## 3. Behavior

### 3.1 A pane is not a run

A pane is a `tmux` session that a person started with `pane start`. `tmux` owns
it: it outlives the verb, the worker and an update of either. It works in the
project's own checkout, not in a run's workspace.

It has no work order, budget, attempt, record, acceptance or review, and spec
121 section 3.9 stands: hub-dispatched work is always a judged run. A halt or a
host pause stops runs and says nothing about panes, and neither `loop` nor
`run` looks at one. A pane that edits the checkout can make it dirty, which the
other verbs then see as they would any person's edit.

### 3.2 Starting

`pane start <path> --tool <claude|codex> [--name <suffix>] [--bypass] [--json]`

1. `<path>` is a registered project (spec 002). Any other is refused as the
   other project verbs refuse it.
2. `tmux` and the tool are found on the person's `PATH`. One missing is refused
   `tmux-missing` or `tool-missing`, exit 2.
3. The tool runs in **ask** mode, set by its own arguments, so that no setting
   of the person's turns the prompts off unseen. `--bypass` turns them off, is
   shown in every list, and exists at the desk only.
4. The session name is `sc-`, the project's directory name, and the suffix or
   the time, reduced to letters, digits, `-` and `_`. The pane id is a new
   random id, held with the project, tool and mode in the session's own `tmux`
   options. That is the only store: a pane that ended is gone from the list.
5. Every value is one element of an argument vector. The shell that `tmux`
   starts only executes its arguments, so nothing given is read as shell text.
   No prompt is taken: the person types it in the pane.
6. The tool runs in the person's own environment and signs in as they do. It
   is not the constructed environment of a run.
7. The verb waits until the session is listed with its id. If it is not within
   five seconds, the answer is `failed`, and says that the start is unknown.

### 3.3 Listing, watching, stopping

| Verb | Does |
|---|---|
| `pane list [--json]` | id, name, project, tool, mode, created, last activity, whether the tool still runs, whether someone is attached, and open questions (section 3.5) |
| `pane attach <pane>` | replaces itself with `tmux`, attached to that pane, so the person watches and types there |
| `pane show <pane> [--lines <n>]` | the last lines of the screen, 40 by default and at most 200, to the terminal that asked; nothing is stored |
| `pane stop <pane>` | ends that `tmux` session, then reads the list: `stopped` once it is gone, else `failed` |

`<pane>` is a pane id or a full session name, matched exactly and never by
prefix. A session without this product's id, one of the prototype's among them,
is not listed and is refused `pane-unknown`. A `tmux` that cannot be read is
refused `panes-unreadable`, never shown as an empty list.

### 3.4 What joins a pane to the worker

`pane start` hands the tool its hooks on the command line: Claude Code as a
settings file, Codex as configuration arguments. It edits no file of the
person's and none of the repository's. These hooks are not the harness's hooks
of spec 002 and satisfy none of its contracts; the person's own hooks and rules
still apply.

A hook runs this binary, which writes one bounded message to a unix socket in
the host directory. The directory is the owner's alone (spec 121 section 3.3).
The worker makes the socket when it starts. With no worker, or none enrolled,
the hook ends silently, and the pane behaves as a plain terminal session.

Each tool version is measured before a pane trusts it: that a hook which prints
nothing leaves the tool's own prompt in charge, that the prompt stays usable
while the hook waits, and that the hook ends when the person answers there. A
version not measured gets a pane with no hooks, and `pane start` says so. Codex
runs a hook only after the person has trusted it once; until then it is a pane
with no hooks too.

### 3.5 The permission question

1. When the tool asks permission, the hook sends the pane's id, the tool call's
   name and its input's digest, and waits. The worker gives the question an id
   and lists it.
2. The terminal's own prompt stays in charge the whole time. When the person
   answers there, the hook ends, the connection closes, and the question is
   withdrawn.
3. A decision from section 3.6 is given to that one hook, once. An allow is for
   this call only. "Do not ask again" is not offered, and neither is any change
   to the call's input.
4. A question ends with the pane, the worker or its time limit of 30 minutes.
   Then the hook prints nothing.
5. Any fault prints nothing: a message that does not parse, one over its bound,
   a lost connection, a restarted worker. A fault never allows and never
   denies.

A question that offers choices, and a tool that only waits for the next
instruction, are not permission questions. They show the pane as `waiting`, and
are answered at the desk: the phone sees no text to choose by.

### 3.6 What the phone may do

Two rows join the closed table of spec 121 section 3.6:

| Act | Class | Does |
|---|---|---|
| answer a pane's question, allow or deny | an allow grants, a deny withdraws | gives the decision to the waiting hook |
| stop a pane | withdraws | section 3.3's stop |

1. Each act's signed subject names this host and the pane id; an act for a pane
   that is gone is refused `pane-unknown`.
2. An allow also names the question id, the tool's name and the input digest.
   All are read from the signed subject alone and compared with what the worker
   holds; a difference is refused `stale-question`. A question no longer open is
   `question-not-open`. A name the phone was shown as `withheld` is refused
   `tool-withheld`, as in spec 188 section 3.3.
3. An allow must verify at assurance `passkey` (section 6 item 2); below it, it
   is refused `assurance-insufficient`.
4. A deny and a stop need no passkey, as spec 121 has it for acts that withdraw.
5. The act id is kept and judged once, as every relayed act's. The host also
   appends one line for each act it executed: the act id, pane id, question id,
   tool name, digest and result. That log is no run record.
6. The answer is `ok` only when the decision was written to a hook still
   connected. What the tool did with it is not known, and is not claimed.

**No desk verb answers a question.** The agent in a pane can run this binary,
and such a verb would let it approve its own call. This is no containment: an
agent that may already run any command can also press keys through `tmux`, as it
can today. The rule only keeps this product from offering a shorter way.

### 3.7 What leaves the host

`hostState` gains `panes`, at most 50, newest first, with a count of those left
out:

| Sent | Never sent |
|---|---|
| pane id, repository id as spec 121 reports it, tool, mode, created, last activity, one of `working`, `waiting`, `ended` or `unknown`, whether someone is attached | the session's name, title and suffix; the screen; anything typed; any path |
| for an open question: its id, the tool's name or `withheld`, the input digest, its expiry | the call's input, and any text of the question |

An open permission question raises one inbox item, resolved when it ends for
any reason. `waiting` raises none (section 6 item 3).

### 3.8 The amended specs

- **039 section 3.1** excludes interactive terminals. This spec permits one
  kind: a `tmux` session in the person's own terminal, started by this verb.
  The cockpit gains no terminal, and no other interface is admitted.
- **121 sections 3.6, 3.9 and 3.11**: the two acts; panes have an owner; "keys
  and screen capture" stay at the desk. Its rule that no text is relayed
  stands.
- **129 section 3.3** gains the item of section 3.7. Its other rules stand.
- **006** gains the `pane` verb group.

### 3.9 Scenarios

| Case | Result |
|---|---|
| start in a registered project | one session; the id answered is the one listed; the tool in ask mode |
| start in a folder that is not registered | refused; no session |
| a suffix or folder name holding `;`, a quote or `$(` | no shell reads it; the name is reduced |
| `--bypass` | the mode is shown as `bypass` in the list |
| a session of the prototype's, or a person's own | not listed; stop is refused `pane-unknown` |
| a pane id that is the start of another | exact match only |
| the worker stops while a pane runs | the pane goes on; its open question falls back to the terminal |
| no worker, or an unmeasured tool version | the pane works; no question is listed |
| the person answers in the terminal first | the question is withdrawn; a later allow is `question-not-open` |
| a relayed allow whose digest differs | `stale-question`; the hook still waits |
| a relayed allow at assurance `idp` | `assurance-insufficient`; the hook still waits |
| a relayed deny | the call is denied once; the pane goes on |
| the same act twice | the second is `act-replayed` |
| a malformed or oversized message on the socket | no question, no decision |
| a relayed act that would start a pane or type into one | `unknown-act`; nothing is run |
| the heartbeat, with a marker on the screen, in the input and in the suffix | the marker is in no byte sent |

## 4. Out of scope

- Starting a pane or typing into one from the phone: the owner decided against
  it (spec 193 section 5).
- Panes in the cockpit or the tray; spec 180 leaves them out, and a view of
  this list there is a later change of its own.
- Claude's own remote control, which reaches a session by another service.
- Taking over the prototype's sessions. They end on their own.
- Judging a pane's work, or turning a pane into a run.
- The platform's act kinds, its item and its page.
- Linux beyond what `tmux` gives: the verbs work there; nothing is measured.

## 5. Resolved decisions

**2026-12-24 (owner's decision, "193 items 1 to 6: as recommended"): panes are
built, and this is their bound.** From it: start, list, watch and stop at the
desk; the phone answers and stops only; the screen stays on the host. The
decision asks for this spec and does not ratify it.

**2026-12-24 (agent's choices, open to the owner at ratification).**

- *`tmux` holds the only state.* A file beside it could disagree with it.
- *Registered projects only*, as every other verb. The prototype listed any
  repository in a folder.
- *No prompt on `pane start`.* An argument is visible to every process of the
  machine, and the person is about to attach anyway.
- *A choice is answered at the desk.* It follows from sending no text.

**2026-12-25 (owner's decision, "go with all your recommendations").** Items 1 to 4
of section 6 as recommended: `--bypass` exists, at the desk only and shown in
every list; an allow from the phone needs a passkey each time; a pane that only
waits alerts no phone; both tools start, and Codex's questions reach the phone
once its hook is measured. Cost: a pane in bypass asks the phone nothing, and a
person learns that an agent finished only by looking.

**2026-12-25 (implementation): what `tmux` holds, and what it reads.** Built:
starting, listing and stopping in `crates/statecraft-host/`, and each tool's
mode arguments. Nothing of sections 3.4 to 3.7 is built.

- A pane id is a UUID, as a host id is.
- A name another session has is refused, and nothing is started.
- `tmux` runs `#(...)` in a start directory, so a project's path is written as
  a format that says only itself.
- Whether the tool runs is asked of the `tmux` pane it was started in, since a
  person may split the window.
- Ask mode is `--permission-mode manual` for Claude Code: 2.1.358 lists that
  name, and still takes `default` without listing it.

**2026-12-26 (implementation): the verbs.** Section 3.3's five verbs are built,
for Claude Code: `pane start --tool codex` waits for the binary to link that
adapter. `pane list` leaves out open questions until section 3.5 is built,
since an empty list would say that none is open.

- *Inside a run attempt* every verb but `pane list` is refused
  `inside-run-attempt`, exit 2, before anything else is read. A pane is a
  person's: an agent that starts or attaches to one could act outside its run,
  under the person's own sign-in, `--bypass` included; `show` would give it the
  person's screen, and `stop` would end the person's work. As with the other
  verbs that check it, this is no containment.
- *What `bypass` means* differs by tool. Claude Code's `bypassPermissions` asks
  nothing and sets no sandbox. Codex's `--ask-for-approval never` asks nothing
  and keeps its `workspace-write` sandbox. `pane list` shows the same word for
  both.
- *The time in a name* is `HHMMSS` in UTC.
- *Inside `tmux`* `pane attach` ends with `tmux`'s own refusal to nest.

**2026-12-26 (implementation): the question socket and the hook's words.** Built,
and joined to no verb and not to the worker yet: the worker's side of section
3.5, and what Claude Code's permission hook reads and prints. `pane start` still
gives no hooks.

- *A measurement that section 3.4 does not pass.* On every version of Claude
  Code measured, the last of them 2.1.358, a no in the terminal ends the waiting
  hook and a yes does not: the call runs, and the hook waits until the session
  ends. Its other two conditions hold on 2.1.358. Sections 3.4 and 3.5 are not
  changed by this entry, so no version is trusted with hooks. What follows is
  the owner's to decide.
- *The socket* is `panes.sock`. A hook sends one line and is answered with one
  word; every other end closes the connection.
- *At most 64 hooks* are served at once. One more is closed, and its terminal
  decides.
- *A name the phone sees as `withheld`* is one that spec 188 section 3.3's rule
  for a run's question withholds.
- *A prompt that offers choices* is `AskUserQuestion` or `ExitPlanMode`.
- *A denied call* tells the agent that the person denied it, and no more.

**2026-12-26 (implementation): the worker's socket and the hook itself.** `host
run` makes the socket and removes it when it stops, and this binary can be run
as a pane's hook. `pane start` still gives no hooks, for the reason the entry
above gives.

- *A socket that cannot be made* is said in the worker's log, and the worker
  goes on: every pane's terminal then decides, and no run depends on it.
- *The hook is no verb.* A tool starts it and takes any output for an answer, so
  it prints a decision or nothing, and exits 0 either way.

## 6. Open for the owner

Nothing is open: items 1 to 4 are answered in section 5 and kept as written.

1. **Whether `--bypass` exists.** (a) Yes, at the desk, shown in every list.
   (b) No: a pane always asks.
   Recommendation: (a). The person can start the tool that way in any terminal,
   and a pane at least shows it.
   Consequence: with (a), a pane in bypass raises no question, so the phone can
   only stop it. With (b), such work stays outside the list.

2. **What an allow from the phone needs.** (a) A passkey each time. (b) The
   sign-in is enough, as an allow for a run accepts today.
   Recommendation: (a). A run is still judged after an allow, and a pane is not:
   the call takes effect in the person's own checkout and environment.
   Consequence: with (a), each allow asks for Face ID or Touch ID. With (b), a
   stolen signed-in phone or browser can approve a call.

3. **Whether a pane that waits alerts the phone.** (a) No: only a permission
   question raises an item, and `waiting` is shown on the page. (b) Every wait
   raises one, as the prototype does.
   Recommendation: (a). The phone can do nothing about such a wait but stop the
   pane.
   Consequence: with (a), a person learns that an agent finished only by
   looking. (b) can be added later without changing the rest.

4. **Codex in the first build.** (a) Both tools start, list, watch and stop;
   Codex's questions reach the phone only once its hook is measured. (b) Claude
   Code alone first.
   Recommendation: (a). The desk part is the same for both.
   Consequence: with (a), a Codex pane may have no questions on the phone at
   first, and `pane start` says so.

## Verification

Written by the implementing change.

```verify:cli
cargo test -p statecraft-cli --locked --test pane_verbs
cargo test -p statecraft-host --locked pane_
cargo test -p statecraft-cli --locked --test pane_hook
cargo test -p statecraft-host --locked --test questions
cargo test -p statecraft-adapter-claude-code --locked --test pane_hook
```
