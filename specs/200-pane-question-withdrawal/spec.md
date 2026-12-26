---
id: "200-pane-question-withdrawal"
title: "A pane's question is withdrawn when the tool shows that the person answered in the terminal"
status: approved
implementation: in-progress
created: "2026-12-26"
summary: >
  Amends spec 194. It trusts a tool's hook only if the hook ends when the person
  answers in the terminal. Claude Code ends it on a no and not on a yes, on every
  version measured, so no pane could offer a question to the phone. The pane now
  also reports when a tool call finishes, when a turn ends and when the next
  prompt is typed, and the question is withdrawn then. Until one of these
  arrives, an answer from the phone changes nothing, and nothing says that it
  did. A subagent's question is asked in the terminal alone.
amends:
  - "194-interactive-panes"
extends:
  # Section 3.2: the signals and what each withdraws.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # Sections 3.1, 3.3 and 3.5: the tool's hooks and what was measured.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # Section 3.1: this binary as the hook.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "194-interactive-panes"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A pane's hooks report to the worker that a tool call finished or failed, that a turn ended and that the person typed a prompt; a report is one bounded message, waits for no answer, prints nothing and exits 0 in every case."
    anchor: "3-1-three-signals"
  - id: "R-2"
    kind: requirement
    text: "A report that a call finished withdraws the oldest open question of that pane with the same tool name and input digest, and no other; a report of a turn's end or of a typed prompt withdraws every open question of that pane; a withdrawn question gives its hook no decision."
    anchor: "3-2-what-a-signal-withdraws"
  - id: "R-3"
    kind: requirement
    text: "A tool version is trusted with hooks only where all seven conditions of section 3.3 were measured on it; a version not measured, or failing one, gets a pane with no hooks, and pane start says so."
    anchor: "3-3-what-is-measured"
  - id: "R-4"
    kind: requirement
    text: "Nothing this product writes about an answer to a pane's question says more than that the decision was handed over to the waiting hook."
    anchor: "3-4-an-answer-that-comes-late"
  - id: "R-5"
    kind: requirement
    text: "A permission question of a subagent is not sent to the worker: its hook ends at once and prints nothing, so that the terminal asks it; and no signal is sent for a subagent's call."
    anchor: "3-5-questions-of-a-subagent"
  - id: "I-1"
    kind: invariant
    text: "A signal only withdraws: no report opens a question, answers one, or carries a prompt's text, a path or a call's input to the worker."
    anchor: "3-2-what-a-signal-withdraws"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.6 gives the result that row names, against a stand-in tool; and the measurement of section 3.3 is recorded for each version trusted."
    anchor: "3-6-scenarios"
    inputs:
      - "specs/194-interactive-panes/spec.md"
      - "crates/statecraft-host/src/questions.rs"
      - "crates/statecraft-adapter-claude-code/testdata/pane-hook/measured.json"
---

# 200: Withdrawing a pane's question

## 1. Purpose

Spec 194 lets the phone answer a permission question of a pane while the
terminal's own prompt stays in charge. It relied on the tool ending the hook
when the person answers there. Measured, a no in the terminal ends it and a yes
does not: the call runs, and the hook waits until the session ends. As written,
no version passes, and no pane gets its hooks.

This spec lets the pane say by other events that the question is over, and says
what an answer given in the time between is worth.

## 2. Territory

This spec establishes no file. It amends spec 194 sections 3.4, 3.5 rule 2 and
3.9; the rest of that spec stands. The implementing change edits the crates that
spec 194 section 2 names and declares its additive `extends` edges there.

## 3. Behavior

### 3.1 Three signals

Beside the hook of a permission question, `pane start` registers hooks for three
events of the tool:

| Signal | When | Carries |
|---|---|---|
| call finished | a tool call ended, whether it succeeded or failed | pane id, tool name, input digest |
| turn ended | the agent stopped and waits for the person | pane id |
| prompt typed | the person sent the next prompt | pane id |

Each hook runs this binary, which sends one bounded message to the worker's
socket and ends. It waits for no answer. A tool may read what a hook prints, or
stop on its exit code, so these print nothing and exit 0, a missing worker and
every fault included. The digest is made as the question's is, so the same call
gives the same digest.

### 3.2 What a signal withdraws

1. *Call finished* withdraws the oldest open question of that pane with the same
   tool name and input digest. A tool gives a permission question no id of its
   call, so these two are what joins them. One report is one call: a second
   question for an equal call stays open.
2. *Turn ended* and *prompt typed* withdraw every open question of that pane.
   All of them are the session's own (section 3.5).
3. The withdrawn question's hook gets no decision and prints nothing, as for
   every other end in spec 194 section 3.5.
4. A signal that matches no open question does nothing. None opens or answers a
   question, so a forged one can only send a question back to the terminal.

A hook that ends, by a no in the terminal or with the session, still withdraws
its question at once. This replaces spec 194 section 3.5 rule 2, whose first
sentence stands: the terminal's own prompt is in charge the whole time.

### 3.3 What is measured

This replaces the conditions of spec 194 section 3.4. A tool version is trusted
with hooks when all of these were measured on it:

1. a question's hook that prints nothing leaves the tool's own prompt in charge;
2. that prompt stays usable while the hook waits;
3. a no in the terminal ends the hook, or one of the signals follows it;
4. after a yes in the terminal the call runs, and the hook ends or one of the
   signals follows;
5. a decision printed after the person answered in the terminal changes nothing;
6. a question's hook that ends without output after a yes in the terminal
   disturbs neither the call nor the session, and neither do the hooks of the
   signals;
7. the tool marks a subagent's question and call, so that both can be told from
   the session's own.

A version that was not measured, or fails one, gets a pane with no hooks, and
`pane start` says so. The rest of spec 194 section 3.4 stands.

### 3.4 An answer that comes late

Between a yes in the terminal and the signal that follows, the question is still
listed: as long as the approved call runs, or the 30 minutes of spec 194. An
answer from the phone in that time is `ok`, since it was written to a hook still
connected, and has no effect. **A deny does not stop a call that was already
allowed at the desk.**

So `ok` means "handed over" and nothing more (spec 194 section 3.6 rule 6), and
no text of this product says that a call was allowed, denied or stopped by such
an answer. The platform's card is asked to say the same.

### 3.5 Questions of a subagent

Claude Code shows no dialog for a subagent's call while a hook waits for it, not
even when the person types the next prompt. It shows one only once the hook has
ended. Sent to the phone, such a question would leave the person at the desk
with nothing to answer, against spec 194 section 3.5: the terminal's own prompt
stays in charge the whole time.

So a question that the tool marks as a subagent's is not sent. Its hook ends at
once and prints nothing, and the terminal asks. The signals of a subagent's
calls are not sent either, since they could match a question of the session.

### 3.6 Scenarios

These replace the row "the person answers in the terminal first" of spec 194
section 3.9. Its other rows stand.

| Case | Result |
|---|---|
| a no in the terminal | the question is withdrawn; a later act is `question-not-open` |
| a yes in the terminal, and the call finishes or fails | the question is withdrawn; a later act is `question-not-open` |
| a yes in the terminal, and the call still runs | the question is listed; an act is `ok` and changes nothing |
| two open questions for equal calls, and one call finishes | the older is withdrawn, the other stays |
| a call that asked nothing finishes | every open question stays |
| the turn ends, or the person types a prompt | every question of that pane is withdrawn, and none of another pane |
| a subagent asks | nothing is sent; the terminal asks |
| a subagent's call finishes that equals an open question of the session | the question stays |
| a signal with no worker, or of another form | nothing is printed; exit 0; every question stays |

## 4. Out of scope

- Stopping a call that already runs. `pane stop` ends the whole pane.
- Codex: no version of it is measured, so its panes have no hooks.
- The words on the platform's card, which are the platform's.

## 5. Resolved decisions

**2026-12-26 (owner's decision, "(a) Also withdraw on later signals").** The
question put was whether to withdraw on later events of the tool or to wait
until the tool ends its hook on a yes. Cost: after a yes at the desk the phone
can show the question until the command ends, and a deny given then does not
stop it.

**2026-12-26 (drafting).**

- *The input digest joins a finished call to its question*, since the question
  names no call. A call whose input the person's own hook changed after the
  question does not match, and its question ends with the turn.
- *A subagent's question stays at the desk* (section 3.5). Cost: the phone cannot
  answer it. Sending it would let the phone answer, and hide the question from
  the person at the desk until it is answered or its 30 minutes end.

**2026-12-26 (implementation): the signals.** The worker withdraws on each of
them, and the hook sends them. `pane start` still registers no hook.

- *What is measured.* Claude Code 2.1.358 meets all seven conditions of section
  3.3. On the older versions only the yes and what follows it was looked at, not
  the rest, so none of them is trusted.
- *Questions and lines are bounded apart*, 64 each: a full list of questions
  must not keep out the signal that would shorten it.

**2026-12-26 (implementation): `pane start` registers the hooks.** A measured
version of Claude Code gets them, and `pane list` shows each pane's open
questions, as spec 194 section 3.3 asks.

- *The settings file* is one for each pane, in the host directory. A start
  removes those of panes that are no longer listed.
- *A pane in bypass* gets no hooks, since it asks nothing.
- *With no worker* the list says that open questions are not known, and shows
  no empty list for them.

## 6. Open for the owner

Nothing is open.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-host --locked --test questions signal_
cargo test -p statecraft-adapter-claude-code --locked --test pane_hook
cargo test -p statecraft-cli --locked --test pane_hook signal_
cargo test -p statecraft-cli --locked --test pane_verbs
```
