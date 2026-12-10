---
id: "115-pre-hook-rejected-calls"
title: "A governed call the provider rejected before its hooks, shown so by every member of the stream on a measured provider version, is recorded as pre-hook-rejected instead of refusing the attempt as gate-bypassed"
status: approved
implementation: complete
created: "2026-12-07"
summary: >
  Amends spec 099. Spec 099 section 3.4 refuses a gated attempt
  gate-bypassed when a governed call the stream names has no gate verdict.
  A call the provider answers before its PreToolUse stage (a tool name the
  session did not offer, input that does not parse, input the tool's own
  validation rejects) has no verdict either, because the gate never ran for
  it, and an unattended run was refused for three such calls. A committed
  capture on Claude Code 2.1.339 shows that for each of those three the hook
  did not run and the call's effect did not happen. Such a call is now
  exempted, only on that provider version and only when every member of the
  stream agrees: the provider's own error wrapper alone, the error flag, no
  permission decision, no hook event, no subagent, the provider's own notes
  beside the result exactly as captured, and for an unknown tool, a tool the
  session did not offer. An exempted call is its own class, pre-hook-rejected,
  named in the attempt's record with the evidence that exempted it and
  counted; it is never a verdict and never a pass. Any other unverdicted call
  refuses the attempt as before.
amends:
  - "099-hook-failure-classes"
extends:
  # The exemption rule's types, and the call evidence it reads.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # The measured rule for Claude Code 2.1.339, its capture, and the stream
  # members it reads.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The comparison's exemption, the launch record's member and the evidence
  # records.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
  # The run path hands the rule to the comparison and appends the records.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "004-execution-adapter"
  - "006-command-surface"
  - "052-provider-golden-captures"
  - "089-adapter-tool-classes"
  - "099-hook-failure-classes"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A governed call with no gate verdict is pre-hook-rejected only when the stream's init event reports a provider version the adapter lists with a committed pre-hook capture, the gate log was read whole and holds no answer it could not tie to a call, the call is the session's own, requested once and answered once, named by no system event, and its result carries the error flag, is the provider's error wrapper alone, has no permission decision and text detail, and matches one listed shape in error class, offered tool, the provider's notes, tool and error line."
    anchor: "3-1-the-exemption"
  - id: "R-2"
    kind: requirement
    text: "Each pre-hook-rejected call is named in the attempt's launch record under preHookRejected, with its count, the provider version and capture that exempted it and what the stream showed about the call, and appended as one evidence record of subject pre-hook-rejected; it is never recorded as a verdict, an admission or a pass."
    anchor: "3-2-the-record"
  - id: "R-3"
    kind: requirement
    text: "An attempt whose every unverdicted governed call is pre-hook-rejected is not refused gate-bypassed; an attempt with any other unverdicted governed call, or whose calls could not be read, is refused gate-bypassed under spec 099 section 3.4 as before, naming the calls not exempted."
    anchor: "3-3-what-refuses"
  - id: "I-1"
    kind: invariant
    text: "A call with no result, an unreadable result, a subagent's call, a call any member of which reads not-recorded, a call on a provider version the adapter does not list, and a call whose result a tool that ran could have written, including the captured forged wrapper, is never exempted."
    anchor: "3-1-the-exemption"
  - id: "I-2"
    kind: invariant
    text: "No record this spec adds carries a result's content, a command's output, a path or a token-like word: the error line is spec 099's redacted one, a note is a key and at most a short lowercase word or a boolean, and an unknown tool is exempted only when its name survives that redaction unchanged."
    anchor: "3-2-the-record"
  - id: "V-1"
    kind: verification
    text: "The committed 2.1.339 pre-hook capture is read back against its streams and hook logs; its three rejected calls are exempted on 2.1.339 and refused on 2.1.337 and on an unnamed version; its forged-error call, and a forged wrapper made to look like the provider's alone, are refused; each condition of section 3.1 broken on its own refuses; and the record and the evidence records name each exempted call and its count."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter-claude-code/tests/pre_hook_capture.rs"
      - "crates/statecraft-home/tests/pre_hook_rejected.rs"
---

# 115: A call the provider rejected before its hooks

## 1. Purpose

Spec 099 section 3.4 matches every governed tool call the provider stream
names to a verdict in the gate log, and refuses the attempt `gate-bypassed`
for a call with none. The first unattended run after it, on spec 102, was
refused for three calls (`bash_placeholder`, `Bash`, `Monitor`) that most
likely never ran: the provider answers a tool name the session did not
offer, input that does not parse, and input the tool's own validation
rejects before its `PreToolUse` stage, so the gate is never asked.

Spec 099 section 5 (2026-12-06) added what the stream shows about each such
call to its record, and a measurement, `provider capture --pre-hook`, of
those three cases and a control. The owner decided on 2026-12-07: "Spec 099
exemption. Approved, narrow: an amending spec that exempts a call only when
the stream shows the provider rejected it before any tool ran, recorded as
its own outcome class (never a pass), pinned to Claude Code 2.1.339." This
spec is that amendment.

## 2. Territory

No file is claimed. The rule's types and the call evidence are
`crates/statecraft-adapter/` and `crates/statecraft-adapter-claude-code/`
(spec 004's), the comparison and the launch record are
`crates/statecraft-home/` (spec 002's), and the run path is
`crates/statecraft-cli/` (spec 006's). The capture is committed under the
Claude Code adapter's
`testdata/stream/captures/pre-hook/2.1.339/`, beside spec 099's 2.1.337 one.

## 3. Behavior

### 3.1 The exemption

At the attempt's end, a governed call the gate log holds no verdict for
(spec 099 section 3.4) is **pre-hook-rejected**, and not gate-bypassed, only
when every condition below holds. Each one fails closed: a member the
adapter did not read, or read as `not-recorded`, fails its condition.

1. **The provider version.** The stream's init event reports a version for
   which the adapter lists a rule, and the rule names a committed pre-hook
   capture taken on that version in which, for each listed shape, the hook
   did not run and the call's effect did not happen. The Claude Code adapter
   lists exactly `2.1.339` (section 5). Any other version, or a stream with
   no version, exempts nothing.
2. **The gate log.** It was read whole: not past the supervisor's limit, and
   not gone or unreadable. And it holds no answer with the identity `-`, an
   answer the gate could not tie to a call, which might belong to this one.
3. **The call.** The event requesting it names no parent tool call (a
   subagent's call is never exempted). The stream requests its identity once
   and carries one result for it. No `system` event names its identity, at
   its `tool_use_id` or at `hook_no_verdict.tool_use_id` (spec 099 section 5,
   2026-12-05: the provider's warning that a hook gave no verdict).
4. **Its result.** It has the error flag. Its kind is `provider-error`: the
   whole content, trimmed, is one `<tool_use_error>` wrapper and holds no
   other opening or closing wrapper tag. The provider recorded no permission
   decision for it, and its detail beside the result is a string.
5. **Its shape.** It matches one shape the rule lists, in every column:

   | Error class | Tool offered | The provider's notes | Tool | Error line |
   |---|---|---|---|---|
   | `unknown-tool` | no | `call_ended=target_unavailable` | any | exactly `Error: No such tool available: <tool>` |
   | `input-invalid` | yes | `input_invalid=true`, `remedy` | any | begins `InputValidationError: <tool> ` |
   | `blocked` | yes | `remedy` | `Bash` | begins `Blocked: ` |

   The notes are the provider's `tool_result_meta` entries naming the call,
   each key other than `id`, written `key=value` when its value is a boolean
   or a word of 1 to 32 lowercase letters and underscores and `key`
   otherwise, a key not of that form written `other`, sorted; they must equal
   the listed set exactly. The error line is spec 099's redacted one, so an
   unknown tool whose name is a path or a token-like word, or past the line's
   cap, does not match and is not exempted. The classes `not-started` and
   `other` are never listed.

The notes and the permission decision are written by the provider beside a
result, not by the tool: a tool that ran can print the wrapper's text
(the captured `forged-error` case), but cannot write the provider's notes for
its call. The shapes are the measured ones and nothing wider.

### 3.2 The record

An exempted call is its own class. It is never a gate verdict: the gate log
is unchanged and no reader that counts admissions counts it.

- The attempt's launch record (spec 002 section 3.31) gains
  `preHookRejected`, omitted when no call was exempted:
  `{"count": <n>, "providerVersion": "...", "capture": "...", "calls":
  [...]}`, each call with its identity, its tool and what the stream showed
  about it (spec 099 section 5, 2026-12-06, and the members this spec reads:
  `hookEvent`, `repeated` and the result's `notes`).
- One `evidence` record of subject `pre-hook-rejected` is appended per
  exempted call, with `callId`, `tool`, `errorClass`, `providerVersion`,
  `capture`, `result`, `subagent`, `offered`, `hookEvent` and `repeated`. A
  record that cannot be written refuses the attempt under `gate-bypassed`,
  as a `gate-bypassed` record that cannot be written does.

Every text member is one spec 099 already redacts or a closed word. A note
carries a key and at most a boolean or a short lowercase word, never a
string the provider copied from the call.

### 3.3 What refuses

The calls that are not exempted are compared as spec 099 section 3.4 has it.
With none left, the attempt is not refused `gate-bypassed`. With any left,
the attempt is refused `gate-bypassed` and its records name those calls, the
exempted ones being recorded under section 3.2 beside them. A stream whose
calls could not be read is refused as before; nothing is exempted from it.

### 3.4 The evidence members

Each call the adapter reads from the stream (spec 099 section 5,
2026-12-06) gains three members: `hookEvent`, whether a `system` event names
its identity; `repeated`, whether its identity is requested or answered more
than once; and the result's `notes`. A result's kind is `provider-error`
only when the wrapper is alone (section 3.1 rule 4); a result whose content
holds a second wrapper tag is `error`.

### 3.5 The amended spec

- **Spec 099 section 3.4**: "A governed call with no verdict is recorded as
  `gate-bypassed`" holds for every call this spec does not exempt.
- **Spec 099 section 5, 2026-12-06** ("No call is exempted"; "Nothing is
  declared from it and section 3.4 does not use it"): superseded for a
  provider version the adapter lists under section 3.1.

No acceptance command of spec 099 is replaced, so this spec declares no
`amends_verification`.

## 4. Out of scope

- Any provider version but the listed one, and any adapter but Claude Code:
  Codex lists none, so its calls are never exempted.
- A call the provider rejects for a reason not measured, such as input that
  parses and fails the tool's schema; each is a later amendment citing a
  capture of it.
- A subagent's call.
- Spec 099 section 3.3's `hook-failure-unmeasured` check, which compares the
  probed version with the `hookFailure` capture's and is unchanged.

## 5. Resolved decisions

**2026-12-07: 2.1.339 only.** The 2.1.339 capture (`provider capture
--pre-hook`, committed under `pre-hook/2.1.339/`) shows each of the three
rejected cases with no hook log line and no effect, and the forged control
with both. The 2.1.337 capture shows the same, but its `unknown-tool` result
carries no provider note, so that shape on 2.1.337 rests on the error text
alone. The owner pinned 2.1.339. Listing 2.1.337, or any later version, is a
later amendment citing its capture.

**2026-12-07: the notes tell the forged wrapper.** In both captures the
forged result is `error`, because the harness puts `Exit code 1` before the
tool's output, and carries a permission decision. Neither is relied on
alone: a tool whose error is passed through unprefixed could print the
wrapper alone. The provider's notes cannot be printed by a tool, and every
shape requires its notes exactly.

**2026-12-07: the rule is the adapter's data, handed in by the run path.**
It names a provider's wording and notes, so it lives in the adapter crate as
a constant beside its capture, and the run path hands it to the comparison
with the stream's version. It is not a member of the adapter declaration
(spec 047): nothing is refused for its absence, only not exempted.

**2026-12-07: an unattributed gate answer disables the exemption.** A
`call -` line is a gate answer for a call the gate could not identify. It
may be this call's, so its hook may have run; no call of that attempt is
exempted.

**2026-12-07: a refusal names only the calls not exempted.** The guard, the
outcome and the record form are spec 099's; the exempted calls are named in
their own records rather than twice.

**2026-12-10: the capture's hook test installs its script staged.**
`the_hook_logs_each_call_it_ran_for` wrote its hook script in place and then
executed it, which is the `ETXTBSY` race spec 004 records, and it failed so
once in a merge queue run. It now installs the script through the adapter
fixture's `install_script`, as the other tests that execute a script they
wrote do. The capture verb itself is unchanged: its hook is executed by the
provider, not by the process that wrote it.

## Verification

The adapter's test reads both committed pre-hook captures back. The home
test runs the comparison over the 2.1.339 streams and over streams built
from them with one condition broken at a time, and writes the records. No
provider is spawned.

```verify:cli
cargo test -p statecraft-adapter-claude-code --locked --test pre_hook_capture
cargo test -p statecraft-home --locked --test pre_hook_rejected
```
