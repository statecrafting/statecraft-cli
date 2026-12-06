---
id: "099-hook-failure-classes"
title: "Every hook event the product delivers or reads declares whether its failure closes, opens or only advises, and a gate the provider skipped is detected"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 008, 015 and 047. Which hook failures refuse and which pass
  is decided today event by event: spec 008 section 3.23 makes Stop advisory
  and every operation gate refuse a check that did not run, spec 015 and
  spec 092 make the startup decision fail closed, and the admission gate
  script exits 2 on each failure it can see. Nothing states the rule for an
  event nobody has classed, and nothing covers the failures the gate cannot
  see: the provider killing a hook at its own timeout, or a hook command that
  never starts, which a provider may treat as a non-blocking error and let
  the call run. This spec gives every hook event one of three classes, gate,
  observation or advisory, with a closed failure rule for each and gate as the
  default; requires each adapter to declare, from measurement, how its
  provider treats a hook that fails without answering; and has the supervisor
  compare the calls the session made with the calls the gate answered, so a
  call that ran without a gate verdict fails the attempt instead of passing
  unseen.
extends:
  # The class table, the declaration's `hookFailure` member and its refusal,
  # and the tool-call identity type.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # The measured declaration and its capture, and the tool calls read from
  # the stream.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  - { spec: "055-codex-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-codex/" }, nature: additive }
  # The harness gate's failure rule, the admission gate's, the end-of-attempt
  # comparison and the lost-observation record.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The dispatch and launch refusals, and the evidence the run appends.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
amends:
  - "008-harness-delivery"
  - "015-managed-session-evidence"
  - "047-capability-seam"
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "008-harness-delivery"
  - "015-managed-session-evidence"
  - "047-capability-seam"
  - "052-provider-golden-captures"
  - "080-work-order-and-questions"
  - "089-adapter-tool-classes"
  - "092-startup-hook-progress"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Every hook event the product delivers to a session or reads from one is classed gate, observation or advisory in one closed table; an event the table does not name is a gate."
    anchor: "3-1-three-classes"
  - id: "R-2"
    kind: requirement
    text: "A gate refuses its operation on every failure: a non-zero exit it did not intend as an answer, a timeout, an unreadable or malformed input or decision, and a missing program; an observation lets its operation proceed and the supervisor records the lost observation as evidence; an advisory event reports and never blocks."
    anchor: "3-2-the-failure-rule-of-each-class"
  - id: "R-3"
    kind: requirement
    text: "An adapter's declaration states, for its pinned provider version and from a capture under spec 052, what the provider does with a gate hook that exits non-zero other than with its blocking code, that it kills at its timeout, and whose command cannot be started; an adapter without that statement is refused for any run that relies on a gate."
    anchor: "3-3-what-the-provider-does-with-a-failed-hook"
  - id: "R-4"
    kind: requirement
    text: "At the attempt's end the supervisor matches each governed tool call in the provider stream, by its tool call identity, to a verdict in the gate log; a governed call with no verdict is recorded as gate-bypassed and the attempt's outcome is refused."
    anchor: "3-4-a-call-that-ran-without-a-verdict"
  - id: "I-1"
    kind: invariant
    text: "No failure of a gate is ever counted as an admission, and no observation failure is ever recorded as an observation that was made."
    anchor: "3-2-the-failure-rule-of-each-class"
  - id: "V-1"
    kind: verification
    text: "A table test names every hook event the adapters deliver and its class; a gate hook made to fail by each of the four failures refuses its call; an observation hook made to fail lets the call run and appends an observation-lost record; a recorded stream holding a governed call with no gate log line ends the attempt refused with gate-bypassed."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/tests/hook_failure_classes.rs"
---

# 099: Hook failure classes

## 1. Purpose

A hook is a program the provider runs at a point in the session. When it
answers, the answer is clear. When it fails, what happens depends on three
things nobody has stated together: what the product meant the hook to do,
what the hook does with its own failure, and what the provider does with a
hook that failed without answering.

The product has answered the first two piecemeal and correctly. Spec 008
section 3.23 separates an advisory Stop from an enforcing operation gate.
Spec 015 rule 26 and spec 092 make the startup decision fail closed. The
admission gate script exits with the provider's blocking code on every
failure it can observe: no attempt directory, a call it cannot hold, no
decision within its wait.

The third is unstated, and it is where a gate can fail open. A provider
may treat a hook killed at its timeout, or a hook command that cannot be
started, as a non-blocking error and run the call. The script cannot answer
for a failure that prevents it from running. The confinement (spec 004
section 3.18) still bounds what such a call can do, but a call that bypassed
the gate today leaves no trace that it did.

## 2. Territory

- The class table and the failure rule, stated here and enforced where each
  hook is written: the harness in `crates/statecraft-home/` (spec 008) and
  the per-attempt gate (spec 015's launch).
- The adapter declaration's new member in `crates/statecraft-adapter/` and
  its value in each adapter crate (spec 047).
- The end-of-attempt comparison in the supervisor (spec 015).

The implementation pull request declares the `extends` edges for those
units.

## 3. Behavior

### 3.1 Three classes

| Class | Decides | Examples today |
|---|---|---|
| `gate` | Whether an operation proceeds. | The admission gate on every tool call (spec 015 rule 26, spec 080); the startup decision (spec 092); the harness's push and pull-request gates (spec 008 section 3.23). |
| `observation` | Nothing; it records what happened. | A hook whose only effect is a log line or an evidence file, such as a post-call record. |
| `advisory` | Nothing; it reports to the session. | Stop (spec 008 section 3.23, the policy of 2026-09-21). |

Each hook the product writes into a session's configuration, and each hook
event it reads from the provider stream, is named in one table that the
harness and the adapters share, with its class. A hook event that table does
not name is a gate. A new event therefore starts closed and is opened by a
change that names it.

### 3.2 The failure rule of each class

A **gate** refuses its operation on each of: a non-zero exit it did not
write as its answer; the provider ending it at a timeout; an input or a
decision file it cannot read or parse; a program it needs that is absent.
This is spec 008's contract 6 stated for every gate, not only the
harness's.

An **observation** lets its operation proceed. Its failure is not silent:
the supervisor, when it finds an expected observation missing or
unreadable, appends an `evidence` record of subject `observation-lost`
naming the event and why. A lost observation is never recorded as one that
was made, and a fold that counts observations reports the lost ones beside
them.

An **advisory** event reports, including that its check could not run, and
never blocks, as spec 008 section 3.23 says.

### 3.3 What the provider does with a failed hook

Each adapter's declaration (spec 047) gains `hookFailure`, stating for its
pinned provider version what the provider does when a gate hook:

1. exits non-zero with a code other than its blocking code;
2. is ended by the provider at the provider's hook timeout;
3. cannot be started (the program is missing or not executable).

Each answer is `blocks` or `proceeds`, and each comes from a capture under
spec 052's rules, not from documentation. A declaration that lacks the
member, or a provider version it was not captured for, refuses any run
whose work order relies on a gate beyond startup admission (spec 080's
`ask` mode and any project with ask paths), naming the missing measurement.

Where an answer is `proceeds`, the product keeps the failure from arising
where it can: the gate's own wait is shorter than the provider's timeout
(spec 080 section 3.6 already refuses an expiry the provider cannot hold),
and the gate program is written by the launcher and checked present and
executable before spawn. What it cannot prevent, section 3.4 detects.

### 3.4 A call that ran without a verdict

The provider stream names each tool call by its identity (spec 015's
capture). The gate log names each call it answered, with the same identity
where the provider gave it to the hook. At the attempt's end the supervisor
matches every governed tool call in the stream to a verdict line in the gate
log. A governed call is one the adapter's tool classes (spec 089) mark as
writing or executing, or any call in `ask` mode.

A governed call with no verdict is recorded as `gate-bypassed`, as
`evidence`, naming the call identity and the tool. The attempt's outcome is
`refused` under that guard, as spec 003 section 3.5 counts a guard's
refusal: the work may be sound, but the run cannot show that its gate saw
it. A call the stream names and the gate log answered is never
`gate-bypassed`, whatever the answer was.

## 4. Out of scope

- Which hooks the harness ships. This spec classes them and does not add or
  remove one.
- Recovering a call that bypassed the gate. The candidate is judged by
  acceptance and review as any other; the outcome says why it cannot land
  unattended.
- Policy or judge answers to held calls: spec 100.

## 5. Resolved decisions

**2026-12-04: unnamed means gate.** The alternative, unnamed means
observation, lets a provider's new event, or an adapter's new hook, run
open until someone notices. A closed default costs a refusal that names the
event, which is the cheaper failure.

**2026-12-04: measure the provider, do not read its documentation.** The
startup decision was settled by capture (specs 015 and 092), and the hook
timeout's behavior is the same kind of fact: version-dependent and
consequential.

**2026-12-04: bypass is detected after the fact, not prevented.** The gate
cannot answer for a failure that stops it from running, and the
confinement already bounds what such a call can change. Detection makes
the bypass a recorded refusal rather than an invisible pass.

**2026-12-04: prior art.** NVIDIA NeMo Relay fails tool-running hook events
closed and observability events open by default, with a global override.
This spec keeps the split and declines the override: a gate that an
operator can open by an environment variable is not a gate.

**2026-12-05: the table is keyed by who writes the hook.** The same
provider event is a gate in one place and not in another: the harness's
`SessionStart` reports state to the session, and the launcher's
`SessionStart` carries the startup acknowledgment the startup decision
rests on. Each row therefore names its source, `harness` or `attempt`, and
the unnamed-is-gate default applies per source. The harness's `SessionStart`
and `PostToolUse` are `advisory`: each reports to the session and neither
stands in front of an operation. No hook delivered today is an
`observation`; the class, its record and its count exist for the first one.

**2026-12-05: the gate log names a call on its own line.** Every answer the
admission gate gives is one appended line, `call <identity> admitted` or
`call <identity> refused`, written as it exits. The identity is the
`tool_use_id` of the call, read only from a key outside any string and only
when exactly one is present; otherwise it is `-`, which matches no call. An
end by a signal is not an answer and writes no such line, so a call whose
gate was ended is never counted as one the gate answered. The consultation
words the log already held are unchanged, and every reader that counts
consultations leaves the `call` lines out.

**2026-12-05: the registered command carries the class.** A gate is
registered as `<command> || exit 2`, so a gate the provider's shell cannot
start (126, 127), or one that exits non-zero without an answer, still answers
with the blocking code; an observation or an advisory hook is registered as
`<command> || exit 0`. This narrows section 3.3's first and third failures
to a provider that does not run the command through a shell, which the
measurement still has to establish.

**2026-12-05: the harness gate without its programs.** The push and
pull-request gate needs `jq` to read the call and `spec-spine` for the
pull-request half. Without `jq`, or with a call `jq` cannot read as an
object, the call is judged on its raw bytes: one that names neither gated
verb passes, and one that does is refused where the repository it acts on
could be a Statecraft project (the session's own repository is one, or the
command starts with a `cd` that cannot be resolved unread); elsewhere the
hook stays inert under spec 008 section 3.14 rule 3. With no `spec-spine`
at all, the pull-request half refuses instead of skipping.

**2026-12-05: where the declaration is checked.** A run whose work order
can ask (`ask` mode, or a project with ask paths) is refused
`hook-failure-unmeasured` at dispatch when the adapter declares no
`hookFailure`, and at launch when the version its confined probe reports is
not the one the declaration was captured on. The launch's check follows
spec 080 section 3.6's hold comparison, so an expiry the probed version was
not measured holding is still refused as that. Codex declares none, since
no capture of it was taken, so a Codex run that can ask is refused.

**2026-12-05: Claude Code 2.1.337 proceeds in all three cases.**
`provider capture <out-dir> --hook-failure` runs three print-mode sessions,
each with one `PreToolUse` hook on `Bash` registered bare, without the
admission gate's `|| exit 2`, and one prompt asking for one `echo` the
settings allow: a hook that logs its start and exits 1; one that logs its
start and outlives a 5-second registered timeout; and one whose program
does not exist. Each answer is `proceeds` when the `echo`'s result carrying a
fresh nonce arrives, and `blocks` when the session ends without it. On
2.1.337 every call ran: after the exit, silently; after the timeout and the
missing program, with an `informational` event tagged `hook_no_verdict`
(`timed_out` true and false). The capture, its three redacted streams and
the two hook logs are committed under the Claude Code adapter's
`testdata/stream/captures/hook-failure/2.1.337/`, and the declaration is
tested against it. The first and third failures cannot arise at the
admission gate as registered, and the second is what section 3.4's
comparison refuses.

**2026-12-06: what the comparison judges at its edges.** A stream whose
tool calls could not be read refuses a gated attempt under `gate-bypassed`,
with evidence saying why. Spec 004's mapping does not read tool-use blocks,
so a block that cannot be read leaves the stream mapped and the attempt
able to complete; a comparison that could not be made is not one that
passed. A gate log longer than the supervisor reads is compared as far as
it was read, and the refusal says the log was truncated. A bypass refusal
is reported after any refusal of the startup decision, under its own guard.

**2026-12-06: a bypass record says what the stream showed.** A call the
provider answers before its `PreToolUse` stage (a tool name the session did
not offer, or input its own validation rejects) also has no gate verdict,
and a record that names only the call cannot tell it from one that ran.
Each `gate-bypassed` record now also carries, per call: whether the stream
holds a result for it (`none` when not), its error flag, its kind (`output`,
`error`, or `provider-error` when the whole content is the provider's own
error wrapper) and, for that kind only, a closed error class and the
error's first line, capped, with paths and token-like words replaced; the
shape of the provider's detail beside it; whether the provider recorded a
permission decision for it; whether a subagent made it; and whether the
init event offered its tool. Where the adapter read none of this the record
says `not-recorded`. The refusal says the calls have no gate verdict, not
that they ran. No call is exempted: section 3.4 counts every governed call
the stream names, and these members are evidence the comparison never
reads.

**2026-12-06: a call the provider rejects before its hooks is measured, not
exempted.** `provider capture <out-dir> --pre-hook` records, for a tool name
not offered, an input that does not parse, an input the tool's own
validation blocks, and an admitted control call, whether the `PreToolUse`
hook ran, whether the call's effect happened, and what the stream shows
about its result. The capture for Claude Code 2.1.337 is committed under
the adapter's `testdata/stream/captures/pre-hook/2.1.337/` and read by a
test. Nothing is declared from it and section 3.4 does not use it: whether
such a call may be exempted is a separate decision, which this evidence
informs and does not make.

## Verification

Each line is one command. The test file is written by the implementation.

```verify:cli
cargo test -p statecraft-home --test hook_failure_classes
```
