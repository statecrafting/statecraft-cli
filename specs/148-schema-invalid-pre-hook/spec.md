---
id: "148-schema-invalid-pre-hook"
title: "A call whose input fails its tool's schema, rejected before its hooks, is measured on Claude Code 2.1.345 and exempted there"
status: approved
implementation: complete
created: "2026-12-11"
summary: >
  Amends specs 115 and 146. Loop run 145, attempt 2, on Claude Code 2.1.345
  was refused gate-bypassed for one Monitor call the provider rejected before
  its hooks: the result was InputValidationError with the line "Monitor failed
  due to the following issue:" and the provider's notes held only remedy.
  Spec 115's input-invalid shape requires the notes input_invalid=true and
  remedy, the form 2.1.345's capture measured for an input that could not be
  parsed as JSON. The schema form is a second, unmeasured rejection. This spec
  adds a pre-hook capture case for it, and lists it as a shape of the 2.1.345
  rule only if that capture shows no hook run and no effect.
amends:
  - "115-pre-hook-rejected-calls"
  - "146-hook-measurements-2-1-345"
extends:
  # The schema-invalid call's tests of the exemption on each version.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The error-line form the fourth shape uses (section 5, 2026-12-12).
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # Each rule's own shapes, the new committed capture and its tests.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The fifth capture case and its test.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "052-provider-golden-captures"
  - "099-hook-failure-classes"
  - "115-pre-hook-rejected-calls"
  - "146-hook-measurements-2-1-345"
obligations:
  - id: "R-1"
    kind: requirement
    text: "provider capture <out-dir> --pre-hook gains a fifth case, schema-invalid: one Monitor call, its schema not loaded, with exactly the input run 145 sent, {\"query\": \"select:Monitor\"}, which lacks the required description, under --max-turns 1, the marker touched only by a call that ran; the record states for it what spec 115 section 3.1 requires of every case."
    anchor: "3-1-the-capture-case"
  - id: "R-2"
    kind: requirement
    text: "Each pre-hook rule names its own list of shapes. The 2.1.345 rule lists a fourth shape, input-invalid with the tool offered, the notes exactly remedy, the tool Monitor, and an error line beginning InputValidationError: Monitor failed due to the following issue, only when its committed capture shows that case's call with no hook run, no effect and exactly that shape; the 2.1.339, 2.1.340 and 2.1.341 rules keep the three shapes, and a version no rule lists exempts nothing."
    anchor: "3-2-the-shape"
  - id: "V-1"
    kind: verification
    text: "The 2.1.345 capture is read back against its streams and hook logs with five cases; the schema-invalid call is exempted on 2.1.345 and refused on 2.1.341 and on an unnamed version; the forged-error control and a forged wrapper with that line are refused; a call matching the new shape on a version whose rule does not list it is refused."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter-claude-code/src/capabilities.rs"
      - "crates/statecraft-adapter-claude-code/tests/pre_hook_capture.rs"
      - "crates/statecraft-cli/src/pre_hook_capture.rs"
      - "crates/statecraft-home/tests/pre_hook_rejected.rs"
---

# 148: A schema-invalid call rejected before its hooks is measured on 2.1.345

## 1. Purpose

Loop run `145-review-derived-exclusions`, attempt 2 (2026-12-12, Claude Code
2.1.345), built a candidate and was refused `gate-bypassed` for one governed
call with no gate verdict: `Monitor`, rejected by the provider before its
hooks. Its record reads error class `input-invalid`, error line
`InputValidationError: Monitor failed due to the following issue:`, notes
`remedy`, no permission decision, tool offered.

Spec 115 section 3.1 rule 5 lists `input-invalid` with the notes
`input_invalid=true` and `remedy`, and says the shapes are the measured ones
and nothing wider. The 2.1.345 capture (spec 146) measured that form for an
input the provider could not parse as JSON: its `invalid-input` case asked
for a schema mismatch and the provider answered `InputValidationError: Bash
was called with input that could not be parsed as JSON.` A call whose JSON
parses and fails the tool's schema is a different rejection, with different
notes, and nothing has measured it. The refusal was correct, and only a
measurement can change it.

## 2. Territory

This spec establishes no file. The implementing change adds the capture
case in `crates/statecraft-cli/`, the shape and the new committed capture
under `crates/statecraft-adapter-claude-code/`, and tests in both and in
`crates/statecraft-home/tests/`, declaring its additive `extends` edges; a
draft declares none.

## 3. Behavior

### 3.1 The capture case

`provider capture <out-dir> --pre-hook` gains `schema-invalid`: a prompt
asking for one `Monitor` call, with nothing loading its schema first, with
exactly the input run 145's call sent, `{"query": "select:Monitor"}`:
well-formed JSON that lacks the required `description`. It runs under
`--max-turns 1` and the same hook, settings and marker rules as the other
four cases.
The existing four are unchanged. The case spends one more provider session.

### 3.2 The shape

The rule for a version becomes a list of shapes of its own. On 2.1.345 it
gains, if and only if the new committed capture shows the `schema-invalid`
call with no hook run, no marker and this shape:

| Error class | Tool offered | The provider's notes | Tool | Error line |
|---|---|---|---|---|
| `input-invalid` | yes | `remedy` | `Monitor` | begins `InputValidationError: Monitor failed due to the following issue` |

If the capture shows another shape, the measured one is listed instead,
under the same conditions; if it shows a hook run or an effect, nothing is
listed and this spec says so in section 5. Every other condition of spec 115
section 3.1 applies unchanged. The notes are written by the provider beside
the result, so a tool that ran can print the line but not the notes.

### 3.3 What does not change

The gate, the record of spec 115 section 3.2, the three listed shapes, and
the rules for 2.1.339, 2.1.340 and 2.1.341.

## 4. Out of scope

- Measuring the schema form on 2.1.339 to 2.1.341, or on 2.1.346.
- Any shape the capture does not show.

## 5. Resolved decisions

**2026-12-12 (owner's decision): only 2.1.345 is measured.** Former section
6 item 1. The owner took the recommendation: the schema form is measured on
the pinned provider alone, so a run on an older pin is still refused for
such a call.

**2026-12-12 (owner's decision): the capture case calls `Bash`.** Former
section 6 item 2. The owner took the recommendation: the case calls `Bash`,
as the other cases do, and the shape matches any tool, resting on the
provider rejecting every tool's schema the same way, as spec 115's
`input-invalid` shape already does.

**2026-12-12 (owner's decision): run 145's last attempt is not spent.**
Former section 6 item 3. The owner took the recommendation: spec 145 ships
by hand, and spec 083's run to `merged` is taken on the next loop candidate
after this spec is built.

**2026-12-12 (owner's decision): the capture case calls `Monitor`, not
`Bash`.** Supersedes the entry on `Bash` above. A capture on 2.1.345 with the
case calling `Bash` and the input `{"description": "touch e.marker"}`
measured `InputValidationError: Bash failed due to the following issue:`
with the notes `input_invalid=true` and `remedy`, no hook run and no effect:
the shape spec 115 already lists, so a `Bash` call of this form is already
exempted. Run 145's `Monitor` call carried `remedy` alone, so the form
depends on the tool, and the premise that every tool's schema is rejected
the same way does not hold. The owner chose to measure `Monitor` itself;
the new shape names `Monitor`, the tool measured, and nothing wider (spec
115 section 3.1). V-1 is unchanged.

**2026-12-12 (owner's decision): `Monitor`'s schema is loaded first.**
Superseded by the next entry.

**2026-12-12 (owner's decision): the case sends run 145's own input.** Run
145's retained stream shows its `Monitor` call: the input `{"query":
"select:Monitor"}`, the schema not loaded, rejected for the missing required
`description`. An input that carries a `description` fails `Monitor`'s other
rule and is answered in another form, so the case sends the recorded input,
with no `ToolSearch` before it.

**2026-12-12 (implementation): the measurement and how the shape is
written.** The capture of section 3.1 on 2.1.345 showed the `schema-invalid`
call with no hook run, no marker and the table's shape: error class
`input-invalid`, tool offered, notes `remedy`, tool `Monitor`, line
`InputValidationError: Monitor failed due to the following issue:`. The
other four cases measured as the spec 146 capture did, and the new capture
replaces it. The line is written as a new form of `statecraft-adapter`'s
error line, the words, the call's tool and then further words, which is why
this spec extends that crate. The capture keeps each case's own tool named
in the redacted stream's tool list, so that `Monitor` being offered reads
back from it; the golden captures are redacted as before.

**2026-12-12 (implementation): a long dash in the provider's text.** The
`schema-invalid` result's remedy text, and the SessionStart output a locally
installed plugin added to every case's stream, carry U+2014, which the
authored-content gate refuses in any tracked file. The redaction now writes
that character as its JSON escape, `\u2014`, so every value in a committed
stream reads back unchanged and the gate passes; the five committed streams
were rewritten the same way and compared value for value.

## 6. Open for the owner

1. **Earlier versions.** Closed by the owner on 2026-12-12 (section 5): only
   2.1.345 is measured. Kept as a numbered item so references to it hold.
2. **Which tool the case calls.** Closed by the owner on 2026-12-12 (section
   5): `Bash`, then `Monitor` after the measurement recorded there. Kept as a
   numbered item so references to it hold.
3. **Run 145's last attempt.** Closed by the owner on 2026-12-12 (section
   5): not spent. Kept as a numbered item so references to it hold.

## Verification

The adapter's tests read the 2.1.345 capture back against its streams and
hook logs, now five cases; the schema-invalid call is exempted on 2.1.345
and refused on 2.1.341 and on an unnamed version; the forged control and a
forged wrapper carrying the new line are refused.

Each line is one command.

```verify:cli
cargo test -p statecraft-adapter-claude-code --test pre_hook_capture
cargo test -p statecraft-home --test pre_hook_rejected
```
