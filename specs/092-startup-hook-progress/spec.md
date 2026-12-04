---
id: "092-startup-hook-progress"
title: "A SessionStart hook_progress event does not decide startup admission"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends spec 015. A SessionStart hook that keeps running after it prints
  is reported by hook_progress before its hook_response, and a hook that sets
  a title is followed by session_title_changed before init; the launcher
  decided at either and refused acknowledged starts. Both now precede the
  decision, the acknowledgment stays on hook_response, and any other event decides.
amends:
  - "015-managed-session-evidence"
extends:
  # The startup-event reader the launch watch skips on.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The launch watch's decision point.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
depends_on:
  - "002-environment-lifecycle"
  - "004-execution-adapter"
  - "015-managed-session-evidence"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The launcher makes the startup decision at the first stream event that is none of: a SessionStart hook_started, hook_progress or hook_response event, or a session_title_changed event; a SessionStart hook_progress event never triggers the decision."
    anchor: "3-1-the-decision-point"
  - id: "R-2"
    kind: requirement
    text: "A hook_progress event is never read as an acknowledgment and never counted as a hook response; only a SessionStart hook_response carries one."
    anchor: "3-2-what-carries-the-acknowledgment"
  - id: "R-3"
    kind: requirement
    text: "Any other event read before the decision, a hook event of another subtype, a hook_progress event of another hook event and any other system event included, is the decision point: the decision is made there, fail-closed, and no event is skipped that this spec does not name."
    anchor: "3-3-everything-else-decides"
  - id: "I-1"
    kind: invariant
    text: "The skip adds no wait of its own: the decision is still bounded by the stream's end and the run's deadline, and the gate's thirty-second wait never releases a tool call without an admitted decision."
    anchor: "3-4-what-bounds-the-wait"
  - id: "V-1"
    kind: verification
    text: "A watch over hook_started, hook_progress, an acknowledging hook_response and init decides admitted at init; over hook_started, hook_progress carrying the acknowledgment and then an assistant turn it decides not-established at the turn with no response read; over an acknowledging response, session_title_changed and init it decides admitted at init; a PreToolUse hook_progress and an unknown SessionStart hook subtype before init each decide where they stand; the adapter classifies the recorded 2.1.336 startup order accordingly."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter-claude-code/src/stream.rs"
      - "crates/statecraft-adapter-claude-code/src/execution.rs"
      - "crates/statecraft-home/src/launch.rs"
---

# 092: A SessionStart hook_progress event does not decide startup admission

## 1. Purpose

Spec 015 section 3.33 places the startup decision at the first event that
is not a `SessionStart` `hook_started` or `hook_response`, and its premise P5
says no other event precedes `init`. Measured on 2026-12-04 (section 5), P5
fails twice. A `SessionStart` hook that prints and keeps running is reported
by `hook_progress` before its `hook_response`; the shipped hook prints its
acknowledgment and then runs `spec-spine check`, so the first gated live run
was refused `not-established` at line 2 with zero responses read. And a
`SessionStart` hook that sets a session title is followed by
`session_title_changed` before `init`, where a decision has no init session
and judges a correct acknowledgment `wrong-session`. Both fail closed, and
both refuse every correctly acknowledged start of their shape.

## 2. Territory

No file is claimed. The implementation extends
`crates/statecraft-adapter-claude-code/` (spec 004's), which reads the
provider's events, and `crates/statecraft-home/` (spec 002's) launch watch.

## 3. Behavior

### 3.1 The decision point

The launcher makes the startup decision at the first stream event that is
none of:

| Event | Why it precedes the decision |
|---|---|
| `system` `hook_started` with `hook_event` `SessionStart` | as before |
| `system` `hook_progress` with `hook_event` `SessionStart` | a startup hook still running; its `hook_response` follows |
| `system` `hook_response` with `hook_event` `SessionStart` | as before; it is read as rule 18 says |
| `system` `session_title_changed` | the effect of a `SessionStart` hook's title, emitted after every `SessionStart` response and before `init` |

Every other rule of section 3.32 rule 26 holds as written: what is judged,
the three decisions, the stop on a refusal, and the decision at the end of a
stream that ends first. This replaces the two-subtype statement of the
decision point in section 3.33, and P5 there reads: no event other than
those four precedes `init`.

`session_title_changed` is named because it was measured, not because it is
harmless in general. It carries a title and a session id and nothing rule 18
reads, and deciding at it, before `init`, refuses every acknowledged start
whose project or provider configuration sets a title.

### 3.2 What carries the acknowledgment

Only a `SessionStart` `hook_response` carries an acknowledgment, as before.
A `hook_progress` event is not a response: it is not collected, not counted
in the "hook response(s) read" of a refusal, and its `stdout` is never read
as an acknowledgment, even when it holds the acknowledgment line: rule 18
requires the hook to have exited `0`, and a progress event carries no exit
code and no outcome, so the hook may still fail after printing; the response
repeats the whole output, so reading both would find two acknowledgments
where the hook printed one; and a hook that never responds is a startup that
did not complete.

### 3.3 Everything else decides

No event is skipped that section 3.1 does not name. A hook event of a subtype
other than the three, a `hook_progress` of any hook event other than
`SessionStart`, and any other `system` subtype read before the decision are
each the decision point: decided there under rule 26 with no init session
read, so refused (P5's fail-closed reading). A new subtype refuses starts
until an amendment names it, and is never waited on.

The hook-enforcement capability's reading (spec 004 section 3.10,
`hook_started` and `hook_response`) is unchanged: a `hook_progress` was only
measured after its hook's `hook_started`, so whether a stream shows hooks
does not change.

### 3.4 What bounds the wait

Skipping adds no wait. A `hook_progress` is followed by its hook's
`hook_response` when the hook exits, before `init`; that is bounded by the
provider's hook timeout and by the run's deadline, at which the supervisor
stops the process and the stream's end decides (rule 26). Throughout, the
admission gate of section 3.33 refuses any tool call that finds no decision
within its thirty-second wait and never releases on a timeout.

## 4. Out of scope

- The shipped hook's order of work: printing the acknowledgment last would
  not survive a slower check or a later version.
- The trial timeline of section 3.33 rule 34, which records a `hook_progress`
  as another event.
- A `hook_progress` scenario in spec 052's golden corpus, which changes the
  qualification suite and is its own change.

## 5. Resolved decisions

**2026-12-04: the measurement.** Claude Code 2.1.328, 2.1.335 and 2.1.336, on
`darwin`, `claude --print --output-format stream-json --verbose`, with a
`SessionStart` hook supplied through `--settings` that prints an
acknowledgment-shaped line, sleeps, then prints again. The stream is
`hook_started`, `hook_progress` (its `stdout` the first line, no `exit_code`,
no `outcome`), `hook_response` (both lines, `exit_code` 0), `init`, on all
three. With user settings excluded (`--setting-sources project,local`) and a
hook that exits at once, there is no `hook_progress`. Adding a second
`SessionStart` hook that returns a `sessionTitle` adds `session_title_changed`
after every response and before `init`, carrying the init event's session id.
A `PreToolUse` hook supplied the same way on 2.1.336 put no hook event of any
subtype in the stream. The gated run `091-provider-qualify` on 2.1.336 was decided at line 2, a
`hook_progress`, with zero responses read.

**2026-12-04: name the title event rather than skip every pre-`init` system
event.** Skipping all of them would let any future subtype sit before the
decision unexamined. Naming the measured one keeps P5 a checked premise.

**2026-12-04: implementation.** The adapter's `SystemEvent` gains
`is_hook_progress` and `is_session_title_changed`; `is_hook` is unchanged.
`execution::is_session_start_hook` also matches a `SessionStart`
`hook_progress`, and `execution::precedes_startup_decision` adds
`session_title_changed`; the launch watch skips on the second and collects
only what `HookResponse::of` reads, a `hook_response`. The tests drive the
watch with the measured order written inline, so no recorded fixture is
added.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-adapter-claude-code --locked --lib execution::tests::startup_event_
cargo test -p statecraft-home --locked --lib launch::tests::startup_progress_
```
