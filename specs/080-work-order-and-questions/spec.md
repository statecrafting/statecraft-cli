---
id: "080-work-order-and-questions"
title: "A run is dispatched under a recorded work order, and a call beyond it becomes a question an operator answers once"
status: approved
implementation: complete
created: "2026-12-02"
summary: >
  Amends specs 002, 003, 004 and 053. Today `run` decides everything about an
  attempt except the spec: one adapter, one fixed deadline, no stated
  authority, and nothing that says what review will look at. And the only
  answers a session gets to a call beyond its authority are a refusal that
  fails the attempt or silence. This spec has `run` write a work order into
  the intent before any effect: the adapter, the authority mode, the budget
  and the review list. A governed call the work order does not cover is held
  by the admission gate as a question; an operator allows that one call or
  denies it, with a reason, and the answer is durable in the run record
  before the session learns of it. A question nobody answers ends the
  attempt interrupted. Nothing is ever answered on a human's behalf.
amends:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "053-operator-input-record"
extends:
  # The work order in the intent, the question and answer records and their
  # fold, the budget clock, and the refusal count leaving an answered denial
  # out.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The admission gate holding a call, the question and answer files in the
  # exchange directory, and the supervisor's desk reading and placing them.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The `run` flags, the `run answer` verb and the request file it queues.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # The project block's `ask` member, carried beside `commands` so that a
  # rewrite of the declaration keeps it (section 3.9, spec 002 section 3.16).
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # The supervisor's deadline moved by the time a question was open, so the
  # budget does not count it (section 3.7, spec 004 section 3.1).
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # The Claude Code mapping states when its `refused` rests on the
  # terminal's denials alone, for the supervisor to reconcile (section 5,
  # 2026-12-06).
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The committed hook-hold measurements the table of section 3.6 cites,
  # beside the adapter's capture sets.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/testdata/stream/captures/hook-hold/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "015-managed-session-evidence"
  - "047-capability-seam"
  - "050-local-halt"
  - "053-operator-input-record"
  - "078-managed-session-write-grant"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Before an attempt's first effect, the intent records a work order naming the adapter, the authority mode, the budget, the question expiry and the review list; no later record rewrites it, and the review list of a run is only ever added to."
    anchor: "3-1-the-work-order"
  - id: "R-2"
    kind: requirement
    text: "Under an admitted startup decision the gate admits a governed call the authority mode covers, holds a call it does not cover as a question, and refuses a call the confinement or the deny floor refuses; it never admits a held call without an answer."
    anchor: "3-3-what-is-asked"
  - id: "I-1"
    kind: invariant
    text: "No answer reaches the gate before its record, naming the question, the operator, the decision and the reason, is durable in the run record."
    anchor: "3-5-the-answer"
  - id: "R-3"
    kind: requirement
    text: "An allow admits exactly the held call, identified by its tool call identity and input digest; a later call with the same input is a new question."
    anchor: "3-5-the-answer"
  - id: "R-4"
    kind: requirement
    text: "A denied call does not run, the session continues, and the denial is recorded as the operator's decision and is not counted as a refusal."
    anchor: "3-5-the-answer"
  - id: "R-5"
    kind: requirement
    text: "A question unanswered at its expiry is recorded expired, the supervisor stops the attempt and its outcome is interrupted; no component answers a question on an operator's behalf."
    anchor: "3-6-a-question-nobody-answers"
  - id: "R-6"
    kind: requirement
    text: "The budget counts the attempt's wall-clock time less the time questions were open; when it is spent the attempt is stopped with its descendants and its outcome is interrupted."
    anchor: "3-7-the-budget"
  - id: "V-1"
    kind: verification
    text: "A run records its work order before any effect; a call beyond the mode is held, recorded as a question, admitted once after an allow and asked again when repeated; a denial lets the session continue and is not a refusal; an unanswered question ends the attempt interrupted; an answer is on disk before the gate reads it."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/record.rs"
---

# 080: The work order, and the question a run asks

## 1. Purpose

A run today is `run <path> <spec-id>`. The attempt's plan is built in the
binary: the one ratified adapter, a prompt of one sentence, a deadline of 900
seconds. The intent records the admission, the base, the contract (spec 003
section 3.1.3), the judge and the posture, and says nothing about what the
operator decided when starting it, because the operator decided nothing.

Spec 078 gives a managed session the edits and commands its confinement
bounds. That is one authority, held by every run. An operator who wants to
watch a first run on a new project closely has no stricter one, and there is
no way for a session to ask. A call the product does not want made without a
human is either admitted with the rest or refused, and a refusal fails the
attempt (spec 003 section 3.5) whatever the operator would have said. The one
live run of this product so far ended `refused` on seven calls nobody was
asked about.

Spec 053 lets an operator steer, and its section 4 says an input never
approves a tool call. That stays true. What is missing is the other
direction: the session asks, the operator decides one call, and the decision
is evidence.

## 2. Territory

- `crates/statecraft-run/` (spec 003's, extended): the work order in the
  intent, the question and answer records, their fold, the budget clock.
- `crates/statecraft-home/` (spec 002's, extended): the admission gate's
  third answer, the question and answer files in the attempt's exchange
  directory, the supervisor's desk.
- `crates/statecraft-cli/` (spec 006's, extended): the flags of `run`, the
  `run answer` verb.

## 3. Behavior

### 3.1 The work order

`run <path> <spec-id>` accepts six choices and records them, with their
defaults when not given, as `detail.workOrder` in the attempt's intent,
beside `detail.contract` and under the same rule: written once, before any
effect, and never rewritten.

| Member | Flag | Default | Rule |
|---|---|---|---|
| `adapter` | `--adapter <name>` | the single ratified adapter | A name outside the ratified set (`adapters::declarations`) is refused. With one adapter ratified the flag changes nothing; it exists so the record names the choice. |
| `mode` | `--mode <worktree\|ask>` | `worktree` | Section 3.2. |
| `budgetSeconds` | `--budget <duration>` | 900 | Section 3.7. At most 86400. |
| `questionExpirySeconds` | `--question-expiry <duration>` | 1800 | Section 3.6. At most 86400. |
| `review` | `--check <name>`, repeatable | `["acceptance"]` | Section 3.8. |
| `operator` | `--operator <name>` | `not-recorded` | Who dispatched. A name, as every operator act in this product carries one; absent, the record says so and asserts nobody. |

The work order also records the host's name as the product home reports it,
and one digest over the members above. A retry (spec 003 section 3.4, spec 048) is a new
attempt under the run's work order: it copies the order into its own intent
and may add to `review`; it changes no other member. A different adapter,
mode or budget is a new run.

### 3.2 The two modes

Both modes carry spec 078's grant, because a managed session has nobody
present to answer the provider's own prompt. What differs is what the
admission gate of spec 015 section 3.32 does with a governed call once the
startup decision is `admitted`.

- **`worktree`**: a call is admitted unless section 3.3 names it.
- **`ask`**: every call that can change something is a question: every call
  of a tool the adapter declares as writing or executing (spec 047's
  declaration gains that list; an adapter that does not declare it is refused
  `capability-undeclared` for this mode). Calls of reading tools are
  admitted.

A plan-first mode, in which the session writes a plan and stops until it is
approved, is not in this spec: section 4.

### 3.3 What is asked

In `worktree` mode a call is held as a question when it is a call of a
file-writing tool whose target, resolved against the workspace, matches an
**ask path**. Ask paths are declared by the repository in the project block
of its committed `.statecraft/environment.json`, beside spec 004 section
3.17's `commands` and under the same rules for who may supply them:

```json
"project": { "ask": ["Cargo.toml", "**/Cargo.toml", "Cargo.lock", ".github/**"] }
```

Each entry is a workspace-relative glob. An absent member declares nothing,
and a `worktree` run then asks nothing. A malformed entry refuses the run and
names it. The declaration is a member of the authority set (spec 005 section
3.3 case 3), so a candidate that narrows it is an authority change.

The gate judges file tools by their target path and nothing else. It does not
read command text to guess what a command will write: spec 078 section 5
records why matching command text bounds nothing. So that a command cannot
write what a file tool would have had to ask for, the supervisor keeps every
existing file an ask path matches read-only inside the confinement (spec 004
section 3.18) for the attempt, and lifts that for one path for the duration
of one allowed call. A platform on which the boundary cannot hold a path
read-only refuses a run whose project declares ask paths, naming the reason.
A command that fails on such a path fails as any command does; it is not a
question, and section 5 records why.

Three things are never questions. A call the startup decision has not
admitted is refused as spec 015 rule 26 says. A call the confinement or the
deny floor refuses is refused, counted and fails the attempt as today. A call
under a halt (spec 050) is denied by the halt.

### 3.4 The question record

When the gate holds a call it writes a question file into the exchange
directory, by a no-replace rename, holding the tool's name, the tool call
identity the provider gave it, a digest of the call's input and the input
itself up to a fixed bound, and then waits.

The supervisor, at its poll, appends a record of kind `evidence`, subject
`question`, identity `question-NNNNNN`, holding the file's content and the
attempt it is for, before it does anything else with the question. The
content is the gate's testimony from inside the confinement and is rendered
as child-attested (spec 004 section 3.18 rule 5); that a question was raised
and when is the supervisor's own observation.

A question is `open`, then exactly one of `allowed`, `denied` or `expired`.
`run show` and `run events` (spec 048 section 3.6) report an open question
with its age. Only one question is open on an attempt at a time, since a
session makes one governed call at a time; a second question file while one
is open is recorded as a defect and denied.

### 3.5 The answer

`run answer <path> <run-id> <question-id> <allow|deny> <operator> <reason...>
[--note <text>]`.

The verb reaches the live supervisor through the request file of spec 050 and
spec 053, published the same way. The supervisor records the answer, as
`evidence` under `question-answer`, naming the question, the operator, the
decision, the reason and the note, and only when that record is durable
writes the answer file the gate is waiting for.

- **Allow** admits the held call and no other. The answer file names the
  question's tool call identity and input digest, and the gate admits only a
  call that matches both. The same input again is a new question. This is
  what "once" means; there is no allow for the rest of the attempt.
- **Deny** refuses the held call. The gate returns the provider's blocking
  answer with the note, if any, as the reason shown to the session, and the
  session continues. The denial is the operator's decision about one call.
  It is recorded as such, it is not a guard's refusal, and spec 003 section
  3.5's count leaves it out: an attempt whose only blocked calls were denied
  by its operator is not `refused` on their account.
- An answer for a question that is not `open`, from a cockpit session without
  a live control grant (spec 053 section 3.4), or naming an attempt that has
  ended, is refused with exit 2 and appends nothing.

The gate's log line for the answered call is what the record reads
`answer-delivered` from, child-attested, as spec 053 reads `acknowledged`.

### 3.6 A question nobody answers

A question expires `questionExpirySeconds` after the supervisor recorded it.
At expiry the supervisor records `expired`, stops the process group, and the
attempt's outcome is `interrupted` under the guard `question-expired`:
nothing about the work was judged. The worktree is kept as an interrupted
attempt's is. Nothing in this product allows, denies or withdraws a question
for an operator, and no default answer exists.

The provider bounds how long a hook may run. Whether the pinned provider
version holds a `PreToolUse` hook for the configured expiry is measured by
the implementing change under spec 052's capture rules; a run whose question
expiry exceeds what the measured provider holds is refused at dispatch,
naming both numbers, and never started on the hope that it will not ask.

### 3.7 The budget

`budgetSeconds` replaces the plan's fixed deadline. The supervisor counts
wall-clock time from the spawn and does not count time during which a
question was open, so an operator's delay is not charged to the run. When the
budget is spent the child is killed with its descendants and the outcome is
`interrupted` (spec 004 section 3.13's deadline row, unchanged). The record
states the budget, the time used and the time spent waiting.

A budget that stops the run and asks whether to extend it is not in this
spec: a stopped print-mode session cannot be resumed until an adapter
declares `continue` (spec 048 section 3.1).

### 3.8 The review list

`review` is a list of check names fixed when the work order is written. This
spec defines one name, `acceptance`: spec 005's `accept`, which every run
already owes. A name no approved spec defines is refused at dispatch. The
list is recorded so that the spec which defines a further check (an
independent judge, requirement coverage, a second reader) can require that a
run return it and that review compare what came back against what was asked;
this spec gives the list no other effect.

A run's review list is only added to: a retry or a later operation may append
a name, and no record removes one.

### 3.9 The amended specs

- **Spec 002 section 3.16**: the project block carries two members another
  spec reads, not one: `commands` (spec 004 section 3.17) and `ask` (section
  3.3 here). Who may supply `ask` is who may supply `commands`: the committed
  project layer only.
- **Spec 003 section 3.1.3**: the intent gains `detail.workOrder`. **Section
  3.5**: a call denied by an operator's answer is not a refusal.
- **Spec 004 section 3.1**: the deadline the protocol carries is the work
  order's budget, with question time excluded. **Section 3.13**: one row is
  added, a question expired, outcome `interrupted`.
- **Spec 053 section 4**: unchanged in what it says of inputs. An input still
  never authorizes. An answer is a different record, raised by the session's
  own call and bound to that call. Section 3.5's rule that nothing remote is
  accepted applies to answers as written there.

No acceptance command of the amended specs is replaced, so this spec declares
no `amends_verification`.

## 4. Out of scope

- **Parallel runs, lanes and a choice of host.** Spec 003 section 3.7 stands:
  one live attempt per repository. The work order records the host and
  chooses nothing.
- **A second adapter.** `--adapter` selects within the ratified set, which
  has one member. Admitting the Codex adapter of spec 055 is the owner's act.
- **Plan first.** It needs a session that stops and is later resumed, which
  is `attempt.continue`, refused for every adapter today.
- **Answers from a phone or a hub.** Local CLI and the loopback cockpit only,
  as spec 053 section 3.5. A hosted answer is `F-01`.
- **Signing an answer with a passkey.** The operator is named as every other
  operator act in this product names one. A signature per human act is its
  own spec.
- **A question written by the agent in prose.** A question is a held tool
  call. A session that wants to ask something else has no channel here.
- **Memory in the context packet.** `F-08` stands.

## 5. Resolved decisions

**2026-12-02: a question is a held call, not a message.** The gate already
stands in front of every governed call and already waits for a decision
(spec 015 rule 26). Holding the call there means the thing asked about is
exactly the thing that would have run, identified by the provider's own call
identity, and an allow can be bound to it. A free-text question would need
the operator's answer interpreted by the session, which is steering, and
spec 053 already provides that.

**2026-12-02: a denial is not a refusal.** Spec 003 section 3.5 fails an
attempt on any refusal because a guard that fires is evidence the session
tried something the product forbids. An operator saying no to one call is
the product working. Counting it would make asking strictly worse than not
asking, and no operator would choose `ask`.

**2026-12-02: ask paths are declared, and commands are bounded by the
boundary.** The alternative is a list of commands that ask (`cargo add`,
`npm install`). It has the weakness spec 078 section 5 names: a session
composes commands, and text matching neither catches the composition nor
spares ordinary work. A path the boundary holds read-only is bounded
whatever writes to it. The cost is stated in 3.3: a command that needs an
ask path fails instead of asking, and the session must reach for a file tool
or stop. Measured use decides whether that is enough.

**2026-12-02: expiry interrupts.** Denying at expiry would let the session
carry on and present a candidate built around a decision no human made.
Interrupting leaves the worktree, the question and the absence of an answer
in the record, and a retry starts clean.

**2026-12-03: four points settled.** `ask` is a mode of one run and not a
project default; a command that needs an ask path fails instead of asking;
the budget defaults to 900 seconds and the question expiry to 1800; the
review list is a member of the work order.

**2026-12-03: implementation, the work order.** The first of three changes
builds section 3.1, the budget as the deadline (3.7) and the review list
(3.8); the question, the answer and the ask paths follow, and until they do
`--mode ask` is refused at dispatch as `capability-undeclared`, since no
adapter yet declares its writing and executing tools (3.2). Choices the text
left open: *The digest* covers the six members of 3.1's table as canonical
JSON; the host is recorded beside it and is not digested, so the same order
dispatched from another host has the same digest. *A duration* is a whole
number of seconds, or one with `s`, `m` or `h`; zero is refused, as a value
past the maximum is. *`--check`* adds to `["acceptance"]`, which every run
owes, and never replaces it. *A retry* that states another adapter, mode,
budget, question expiry or operator is refused naming the member; stating
the recorded value again changes nothing. *The run's order* is the one its
first recorded intent holds; a run begun before this spec has none and its
next attempt writes a fresh one. *The host* is the name the operating
system reports: the kernel's own record where it is a file, else `hostname`,
else `uname -n`, at fixed system paths; `not-recorded` when none answers. *A refusal* of
the order is exit 2 with the reason `work-order-refused` and the member
named, decided under the repository lock before anything is appended; a
value that is not a mode or a duration at all is usage. *The record* states
the budget under `budget` in the attempt's outcome, with the seconds used
and the seconds waited, the latter zero until a question exists.

**2026-12-03: implementation, the question library.** The second change
builds the question library and lands in two parts for size: the records
here, the gate's third answer and the supervisor's desk next; the `run
answer` verb and the launch that uses them follow. `implementation` stays
`in-progress`. *A project that declares ask paths is refused* at dispatch
on every platform today: the confinement's policy is fixed when the child
is spawned, so nothing can hold a path read-only and lift it for one
allowed call, and 3.3's own sentence then refuses the run, as
`boundary-unavailable`. That stands until a boundary primitive that can
hold a path read-only and lift it for one call exists. *The hook hold is
unmeasured*: no measured hold is committed for any harness version, so a
run that can ask is refused naming its expiry and a measured hold of 0
seconds.
A run that cannot ask (`worktree`, no ask path) is not refused on that
account. *An answer binds* by the digest of the whole call as the gate
received it and by the tool call identity; the record also states the
digest of the input alone, and the input itself up to 64 KiB. *A second
call held* while a question of the same attempt is open is recorded as a
defect, since 3.4 lets one question be open at a time. *An answer's
refusals* are `question-not-open`, `control-not-granted`, `attempt-ended`
and `invalid-answer`, and a refused answer appends nothing. *An answer is
queued* as a request file beside the run's records, published and drained
as spec 050's and spec 053's requests are, and the supervisor alone writes
the chain. *A question open when its attempt ends* for another reason is
recorded `expired` with `attempt-ended`. *A stream refusal* naming a denied
question's tool call identity is recorded under `operatorDenials` and not
counted; a record with none carries no such member. *The project's `ask`
member* is carried by the declaration's reader so a rewrite keeps it.

**2026-12-03: the time used is read from the record's clock.** The
record's `usedSeconds` is the difference of two readings of the clock the
record's timestamps come from, so the two always agree and a fixed clock
gives a fixed value; a clock that stepped back reads zero. The budget itself
is still kept on a monotonic clock. The first form read the monotonic clock
for both, and two runs of one case then differed by a second in a hashed
record, which the application-equivalence comparison reports as a
difference.

**2026-12-03: implementation, the supervisor's desk.** The supervisor's
half of the gate, ahead of the script that holds a call. *The gate is two
halves.* The script inside the confinement is a shell program and cannot
read a call's JSON faithfully, so it will only hold the call and publish its
bytes named by their digest; the supervisor judges them outside the
confinement, answers `admit` to a call the mode covers and records every
other as a question before anything else. *A call with no tool call
identity*, one that is not JSON, and one whose bytes do not digest to its
name cannot be bound to an answer: each is recorded as a defect and denied.
*In `ask` mode* the adapter's classes name reading tools too, and a tool
they do not name is a question. *An ask path* is `/`-separated segments
where `*` and `?` stay within a segment and a whole segment `**` spans any
number; a target is matched as written and as its real location, without
regard to ASCII case, so a link or a case-insensitive filesystem hides
nothing. The judging of ask paths is built and tested and stays unreachable
from `run` while a project that declares them is refused. *A file-writing
call that names no target* is asked about. *The measured hook-hold table*
is committed empty.

**2026-12-03: implementation, the gate script.** The script's half of the
gate. It takes its file name exclusively and renames into it: a hard link,
the shell's no-replace publication, would put a doubly linked file in the
product home for a moment, which another launch's boundary scan refuses.
*A denial* is returned as the gate's blocking exit with the reason on
standard error. *The gate waits* 30 seconds past the expiry, so the
supervisor's expiry and not the gate's wait ends an unanswered question.
*An attempt that asks and has no gate* (a project requiring no harness
revision) is refused before its intent is written. An attempt that cannot
ask is given no questions directory, and its gate logs and answers what it
did before this section.

**2026-12-04: implementation, the desk wired into `run`.** The question
desk is wired into the launch, and `run answer` exists; `implementation`
stays `in-progress`. *Dispatch* decides what an attempt's gate asks about
before anything is appended, in this order: `project.ask` is read from the
committed declaration at the base, and a member that is not a list of strings
or holds a malformed entry refuses the run as `ask-paths-malformed`, naming
it; an attempt that can ask needs the adapter's tool classes
(`capability-undeclared`); declared ask paths are refused
`boundary-unavailable`, as the entry of 2026-12-03 says; an attempt that can
ask in a project that declares no environment has no gate to hold a call and
is refused `work-order-refused` naming `mode`; then the expiry rule of 3.6.
*The provider version* is not known before the intent, so the expiry rule is
asked with none and every run that can ask is still refused there, as before
this change; the change that commits a measured hold must also say which
version is compared at dispatch. *An expired question* stops the attempt from
the supervisor's poll, and the outcome is `interrupted` with the guard,
question and sentence under `questions.expired`; it is not a counted refusal.
A halt or an abort in the same poll is the operator's stop and is acted on
first. *The budget's deadline* moves by the time a question was open, read
from the desk on every turn of the supervision loop. `usedSeconds` is still
read as the entry of 2026-12-03 says, and `waitingSeconds` is the time a
question was open, on the monotonic clock the budget is kept on. *`run
answer`* is decided against the record before anything is queued, so a
refused answer queues nothing; with no live supervisor it is recorded under
the lock and no gate learns of it. `--note` takes one argument and comes last,
and `answer` is reserved after `run` as `events` is. *`run show` and `run
events`* report each open question of the run under `openQuestions`, aged by
the clock the verb reads; `run events` reports them whatever its cursor.

**2026-12-05: implementation, measuring the hold.** The measured-hold table
stays empty, so every run that can ask is still refused. *The measurement* is
`provider capture <out-dir> --hook-hold <seconds>`, a flag on spec 052's verb:
one session launched as each scenario is, asking for one Bash `echo` of a
fresh nonce, with one `PreToolUse` hook on `Bash` registered as the run's gate
is (a timeout of the hold plus 60 seconds) and the `echo` allowed. The hold is
1 to 86430 seconds, the longest expiry plus the gate's margin. *Delivery is
attested* by the hook appending `started`, a `beat` each second and `ended` to
`hook.log` in the directory given, and by stamping each stream line on
arrival. The call was held when the hook ended and the nonce's tool result
arrived after; otherwise, once the hook started, the provider gave up, and the
seconds to its first act without the hook's answer are its measured limit,
exit 0. A hook never called measured nothing, exit 4. `hook-hold.json` names
the probed version, the verdict and the entry the table may take: the hold
asked when honoured, the limit when not. *The version compared* is the one
the launch's confined `--version` probe reports, the run path's only probe
(spec 015 rule 32). Dispatch first refuses, appending nothing, an expiry no
measured version holds; the probed version is then compared in the boundary
preparation, before the intent and any session, and refused as
`work-order-refused` naming `questionExpirySeconds`, the comparison under
`hookHold`. An admitted attempt records it under `questions.hookHold`.

**2026-12-05: the hold of Claude Code 2.1.337 is measured.** One capture
with `--hook-hold 1830` on macOS: `held`, the call delivered 1830 seconds
after the hook began. The table takes `("2.1.337", 1830)`; the result is
committed under spec 052's fixtures as `captures/hook-hold/2.1.337/`, its
`program` cut to the file name, which the verb now writes. No question has
yet been asked in a live run.

**2026-12-06, R-4:** a `refused` resting only on terminal denials, each matching
an operator's deny by call identity, takes the outcome without them.

## Verification

Each line is one command, and each names a test the implementing change
added. What only a live session shows was shown on 2026-12-06 (Claude Code
2.1.337, macOS): `run --mode ask` on a scratch target's spec `003-motto` held
four calls as questions (two Bash calls, a ToolSearch and the Write the spec
asked for) and admitted its reading calls. The operator denied the first Bash
call with a note and allowed the other three through `run answer`, each
answer durable before the gate's `answer-delivered`. The attempt concluded
`completed` with no refusal counted and the denial under `operatorDenials`,
29 of its 43 seconds spent waiting, and `accept` accepted its candidate. One
residual stands: the gate writes a question file inside the confinement, so a
child could fabricate a question naming a call a provider deny rule blocked,
and only an operator's deliberate deny of it would then keep that call from
counting as a refusal.

```verify:cli
cargo test -p statecraft-run --locked --test work_order
cargo test -p statecraft-run --locked --test question
cargo test -p statecraft-home --locked --test question_gate
cargo test -p statecraft-cli --locked --test run_startup work_order_
cargo test -p statecraft-cli --locked --test run_startup question_
```
