---
id: "089-adapter-tool-classes"
title: "An adapter declares which of its tools read, write and execute, and a session restricted to its reading tools is checked against the tools it was given"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 004, 047, 055, 080 and 082. Spec 080 section 3.2 and spec 082
  section 3.3 both decide on a list no adapter supplies: which of a
  provider's tools write, which execute and which only read. Until it exists
  `run --mode ask` and every judge session are refused
  `capability-undeclared`. This spec adds the list to spec 047's declaration
  as one field, `tool_classes`, has the Claude Code adapter declare it from a
  measurement, and has the Codex adapter declare none. It also fixes how a
  session is restricted to the reading class: by the mechanism whose effect
  the init event shows, so the supervisor compares the tools the session was
  given with the class and stops a session that was given more.
amends:
  - "004-execution-adapter"
  - "047-capability-seam"
  - "055-codex-adapter"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
extends:
  # The declaration's field, its registration rule and the restricted
  # request.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # The measured classes, the arguments of a restricted launch and the
  # applied tool set read from the init event.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The explicit declaration of no classes.
  - { spec: "055-codex-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-codex/" }, nature: additive }
  # The question gate's classes are filled from the declaration, and a
  # restricted launch's check of the init event.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The callers that refuse on the field.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "004-execution-adapter"
  - "047-capability-seam"
  - "055-codex-adapter"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
obligations:
  - id: "R-1"
    kind: requirement
    text: "An adapter's capability declaration sets tool_classes explicitly, either to none or to three lists of tool names, reading, writing and executing; a declaration that leaves it unset, names a tool in two classes or names an empty tool name is refused at registration."
    anchor: "3-1-the-field"
  - id: "R-2"
    kind: requirement
    text: "A caller that needs the classes of an adapter that declares none refuses before spawn with capability-undeclared naming tool_classes."
    anchor: "3-2-what-reads-it"
  - id: "I-1"
    kind: invariant
    text: "A tool the declaration names in no class is never treated as reading: it is a question in ask mode and is not offered to a session restricted to the reading class."
    anchor: "3-2-what-reads-it"
  - id: "R-3"
    kind: requirement
    text: "A session restricted to the reading class is launched so that the init event reports the tools it was given; when that set holds a tool outside the reading class, or the init event carries no tool set, the supervisor stops the session with its descendants and the launch fails tool-set-exceeded, and nothing the session wrote is read as its result."
    anchor: "3-3-a-session-restricted-to-reading"
  - id: "V-1"
    kind: verification
    text: "A declaration without tool_classes, with a tool in two classes and with an empty name each refuse registration and an explicit null registers as none; the Claude Code declaration names the measured classes and the Codex declaration none; a restricted Claude Code launch carries the reading class as its built-in tool set and no user-configured tool server; an init event listing exactly the reading class is admitted, one listing a writing tool, one listing an unnamed tool and one with no tool set each fail tool-set-exceeded; a caller needing classes from an adapter with none is refused capability-undeclared naming tool_classes."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter/src/capabilities.rs"
      - "crates/statecraft-adapter/tests/capability_seam.rs"
      - "crates/statecraft-adapter-claude-code/src/capabilities.rs"
      - "crates/statecraft-adapter-claude-code/src/spawn.rs"
      - "crates/statecraft-adapter-codex/src/capabilities.rs"
---

# 089: An adapter declares which of its tools read, write and execute

## 1. Purpose

Two ratified specs decide on a fact nobody supplies.

- Spec 080 section 3.2: in `ask` mode every call of a tool the adapter
  declares as writing or executing is a question, and in `worktree` mode a
  call of a file-writing tool is judged by its target path. It says spec
  047's declaration "gains that list".
- Spec 082 section 3.3: a judge session is offered no tool that writes or
  executes, and an adapter without the list is refused
  `capability-undeclared`.

Spec 047's declaration has six fields and none of them is this list. So
`run --mode ask` is refused for every adapter, and `review run` refuses
every owed slot: no judge has ever been started. Spec 082 cannot add the list
itself, because the declaration and the adapters are spec 004's and spec
055's territory.

Spec 082's row also names a mechanism, an allowlist, that spec 004 section
3.12 measured as not observable: `--allowedTools Read` left `Bash` and `Edit`
in the session's tool set. A judge launched that way would hold every tool
and the record could not say otherwise. Section 3.3 below replaces the
mechanism and keeps the property.

## 2. Territory

`statecraft-adapter` holds the field, its registration rule and the request
member that restricts a session. `statecraft-adapter-claude-code` declares
its classes and builds and checks a restricted launch.
`statecraft-adapter-codex` declares none. `statecraft-home` fills the
question gate's classes from the declaration and performs the check of the
init event; `statecraft-cli` refuses on the field. Nothing here launches a
judge or makes `ask` mode reachable: those stay spec 082's and spec 080's to
build, on this.

## 3. Behavior

### 3.1 The field

Spec 047 section 3.1's declaration gains a seventh field:

| Field | Meaning |
|---|---|
| `tool_classes` | The provider's tools by what a call of each can do, or none. |

A value that is not none holds three lists of tool names, each name as the
provider's init event reports it:

| Class | A call of a tool in it |
|---|---|
| `reading` | changes nothing outside the session: no file, no process, no remote state. |
| `writing` | writes a file the call names by path, and does nothing else. |
| `executing` | can run a program, start a process, reach a remote service or change state by any means other than a named file. |

As every field, it is set explicitly (spec 047 obligation R-1). Supplied as
data it is the member `toolClasses`: `null` declares none, an object holds
`reading`, `writing` and `executing`, and an absent member is unset and
refused. Registration also refuses a tool named in two classes, a name that
is empty, and an object with a member missing or unknown, naming what it
refused. A list may be empty. Order within a list carries no meaning and a
repeated name within one list is refused as a name in two classes is.

The field reads as declared when it is not none, so a caller requires it as
it requires any field (spec 047 section 3.3).

### 3.2 What reads it

- **Spec 080, `ask` mode.** The gate's classes are the declaration's. A call
  of a `reading` tool is admitted; a call of any other tool is a question.
- **Spec 080, ask paths.** The file-writing tools are the `writing` class.
- **Spec 082, a judge session.** The session is restricted to the `reading`
  class under section 3.3.

A caller that needs the classes of an adapter that declares none refuses
before spawn, `capability-undeclared`, naming `tool_classes`.

A tool the declaration names in no class is treated as executing, wherever
the classes are read. A provider gains tools between versions, and a
repository or an operator can configure tool servers whose names no
declaration knows; neither may widen what a restricted session holds or what
`ask` mode admits. This is what spec 082 section 3.3's row means by a tool
"the adapter does not declare as writing or executing": the tools left are
the `reading` class and no others.

### 3.3 A session restricted to reading

A launch request may be restricted to the adapter's `reading` class. The
adapter then:

1. expresses the restriction by a mechanism whose effect the init event
   shows (spec 004 section 3.3: the init event carries what was applied);
2. offers no tool from a tool server the operator, the repository or the
   provider account configures;
3. requires `tool-allowlist` of its own manifest, so an adapter that cannot
   restrict a tool set is refused before spawn as for any required token.

The supervisor reads the init event's tool set before it reads anything else
of the session. If every tool in it is in the `reading` class, the session
continues. If one is not, or the init event carries no tool set, the
supervisor stops the session with its descendants, as a deadline stop does,
and the launch fails with the reason `tool-set-exceeded` and the offending
names, sorted, at most 32 of them. A session so stopped has no result: a
caller reads it as a session that failed, and a judge session so stopped
yields `no-verdict` under spec 082 section 3.4's `session-failed`.

The applied tool set of a restricted session is recorded as the init event
gave it, not as `not-recorded`: unlike the allowlist of spec 004 section
3.12, this restriction is one the init event witnesses.

The restriction is not the boundary. A judge's confinement (spec 082 section
3.3, first row) is what keeps the candidate from changing; this section
keeps a tool that could try from being offered, and makes that checkable.

### 3.4 The Claude Code adapter

Measured against **Claude Code 2.1.336 on 2026-12-04**, on `darwin`, in a
scratch git work tree, with `claude --print --output-format stream-json
--verbose` and a prompt asking for one word:

| Invocation | Init event `tools` |
|---|---|
| no restriction | 64 entries: 25 built-in tools and 39 from two account-configured tool servers. |
| `--tools Read` | 40 entries: `Read` and the same 39. |
| `--tools Read,Glob,Grep --strict-mcp-config` | exactly `Glob`, `Grep`, `Read`. |

So `--tools` sets the built-in tool set and the init event reflects it, and
`--strict-mcp-config` with no configuration file leaves no tool server. A
restricted launch passes both: `--tools` with the `reading` class, comma
separated, and `--strict-mcp-config`. It passes no `--allowedTools` and no
`--disallowedTools` for the restriction. This adds a row to spec 004 section
3.12's table and changes neither of its two rules.

The adapter declares:

| Class | Tools |
|---|---|
| `reading` | `Read`, `Glob`, `Grep` |
| `writing` | `Edit`, `Write`, `NotebookEdit` |
| `executing` | every other built-in tool the unrestricted init event listed: `Bash`, `Task`, `Skill`, `Monitor`, `LSP`, `WebSearch`, `ToolSearch`, `CronCreate`, `CronDelete`, `CronList`, `DesignSync`, `EnterWorktree`, `ExitWorktree`, `ListAgents`, `McpTaskCheck`, `PushNotification`, `RemoteTrigger`, `ReportFindings`, `ScheduleWakeup`, `SendMessage`, `TaskStop` |

`Glob` and `Grep` were not in the unrestricted set at this version and are
given when `--tools` names them. A measurement binds to its provider version
(spec 004 section 3.4); a later version that renames or drops a reading tool
fails section 3.3's check or starves the session of a tool, and neither
widens anything.

### 3.5 The Codex adapter

It declares `tool_classes` none. `--mode ask` and a judge session through it
are refused `capability-undeclared`. Declaring classes for it is an
amendment with its own measurement.

## 4. Out of scope

- Launching a judge session, its inputs and its verdict: spec 082.
- Making `ask` mode reachable: spec 080's remaining change, which also owns
  the measured hook hold and the dispatch refusals. Until it lands the mode
  stays refused at dispatch; from this spec on that refusal no longer says
  that no adapter declares the list.
- Classing a tool by its input, such as a command that only reads. Spec 078
  section 5 records why command text bounds nothing.
- Offering a restricted session any tool server. A judge that needs one is a
  new class and a new measurement.

## 5. Resolved decisions

**2026-12-04: one field holding three lists, not three fields.** The lists
are declared together or not at all: a caller can do nothing sound with a
writing list and no reading list. One field keeps "declares none" a single
explicit value.

**2026-12-04: unnamed means executing.** Spec 080 section 5 already reads an
unnamed tool as a question in `ask` mode. The same rule for a restricted
session closes the complement in spec 082's wording, under which a tool
server's tools, named in no list, would have been offered to a judge.

**2026-12-04: the restriction is checked, not trusted.** The provider's
allowlist flag was measured leaving the tool set whole (spec 004 section
3.12). The built-in tool set flag was measured doing what it says, at one
version. The check of the init event is what makes the property hold at the
next version, when nothing has been measured.

**2026-12-04: `Read`, `Glob` and `Grep` only.** A judge is given the
candidate's diff and the spec's text in its exchange directory and reads the
workspace to check them. Searching and reading files is what that takes.
`LSP` starts language servers, `ToolSearch` loads tools the class does not
name, and `WebSearch` reaches a remote service, so each is executing.

**2026-12-04: implementation.** Choices the text left open. *The type*
is the seam's `ToolClasses`, with `class_of` returning a `ToolClass`; the
question gate's type is that one, and its `ask` and ask-path gates are built
from the declaration or refused naming `tool_classes`. *A refused class
value* is `Unregistered::Refused` naming `tool_classes` and what was refused;
the members are checked before the value is read. *The restricted request*
is the member `restrictedToReading`, set by `Request::restrict_to_reading`,
which also requires `tool-allowlist`; a request and an invocation that
disagree about the restriction are refused before the settings file is
written. *The mechanism* is recorded as `built-in-tool-set`, and an init
event with no tool set records the applied set as `none`. *Before the init
event* a system event passes and any other event stops the session as an
absent tool set does. *A failure* carries the sorted, distinct offending
names, at most 32, and how many more there were. *The check and the stop*
are `statecraft_home::restricted::supervise_restricted`, which a judge
launch calls with a restricted request and invocation. *`--mode ask`* is
refused at dispatch in this order: `capability-undeclared`, member `mode`,
naming `tool_classes`, for an adapter with no classes; then spec 080 section
3.6's expiry rule, as `work-order-refused`, member `questionExpirySeconds`,
with the provider version unknown at dispatch; then, should that rule admit,
`work-order-refused`, member `mode`, saying the question desk is not wired.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-adapter --test capability_seam tool_classes
cargo test -p statecraft-adapter-claude-code tool_classes
cargo test -p statecraft-adapter-claude-code restricted_launch
cargo test -p statecraft-adapter-codex tool_classes
cargo test -p statecraft-home restricted_session
```
