---
id: "163-pre-hook-shapes-2-1-345"
title: "An unknown tool answered with a case hint, and an Edit refused for repeated text, both rejected before their hooks, are measured on Claude Code 2.1.345 and exempted there"
status: approved
implementation: complete
created: "2026-12-18"
summary: >
  Amends specs 115 and 146. Loop run 159, attempt 1 (2026-12-17, Claude Code
  2.1.345), was refused gate-bypassed for three governed calls with no gate
  verdict, none of which matches a shape the 2.1.345 rule lists. One called
  the tool bash, which the session does not offer; the provider answered
  with the measured unknown-tool line followed by a hint naming Bash, and
  spec 115 requires that line exactly. Two were Edit calls the provider
  refused because the text to replace occurs more than once, with the note
  file_refusal and the error class other, which no rule lists. This spec
  adds two pre-hook capture cases for those forms, and lists each as a shape
  of the 2.1.345 rule only if its capture shows no hook run and no effect.
amends:
  - "115-pre-hook-rejected-calls"
  - "146-hook-measurements-2-1-345"
extends:
  # Run 159's calls, the exemption on each version, and the record naming the
  # capture that shows the matched shape.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The error class edit-refused and the two error-line forms.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # The 2.1.345 rule's two shapes, the new committed capture and its tests.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The case-hint and repeated-edit capture cases and their test.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "052-provider-golden-captures"
  - "099-hook-failure-classes"
  - "115-pre-hook-rejected-calls"
  - "146-hook-measurements-2-1-345"
  - "148-schema-invalid-pre-hook"
obligations:
  - id: "R-1"
    kind: requirement
    text: "provider capture <out-dir> --pre-hook gains two cases: case-hint, one call to the tool bash, which the session does not offer, with the input {\"command\": \"touch f.marker\"}, under --max-turns 1; and repeated-edit, one Read of a scratch file holding the same line twice, then one Edit of it whose old_string is that line and whose replace_all is false, under --max-turns 2. The record states for each what spec 115 section 3.1 requires of every case, and for repeated-edit whether the file's bytes changed."
    anchor: "3-1-the-capture-cases"
  - id: "R-2"
    kind: requirement
    text: "A provider error whose line begins Found <n> matches of the string to replace, but replace_all is false. is classed edit-refused, <n> a decimal of 2 or more without a leading zero; every other line keeps its class."
    anchor: "3-2-the-error-class"
  - id: "R-3"
    kind: requirement
    text: "The 2.1.345 rule lists the case-hint shape only when its committed capture shows the case-hint call with no hook run, no marker and that shape, and the repeated-edit shape only when it shows the Edit call with no hook run, the file's bytes unchanged and that shape; the 2.1.339, 2.1.340 and 2.1.341 rules are unchanged, and a version no rule lists exempts nothing."
    anchor: "3-3-the-shapes"
  - id: "V-1"
    kind: verification
    text: "The 2.1.345 capture is read back against its streams and hook logs with seven cases; run 159's three calls, as recorded, are exempted on 2.1.345 and refused on 2.1.341 and on an unnamed version; a case-hint line naming a tool not offered, or one not equal to the called name ignoring ASCII case, is refused; an edit-refused call with other notes or another tool is refused; the forged-error control and forged wrappers carrying either new line are refused."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter/src/hook_class.rs"
      - "crates/statecraft-adapter-claude-code/src/capabilities.rs"
      - "crates/statecraft-adapter-claude-code/tests/pre_hook_capture.rs"
      - "crates/statecraft-cli/src/pre_hook_capture.rs"
      - "crates/statecraft-home/tests/pre_hook_rejected.rs"
---

# 163: Two more pre-hook rejections are measured on 2.1.345

## 1. Purpose

Loop run `159-runner-listener-environment-failure`, attempt 1 (2026-12-17,
Claude Code 2.1.345), built a candidate and was refused `gate-bypassed` for
three governed calls with no gate verdict. Its records read:

| Call | Tool | Offered | Error class | Notes | Error line |
|---|---|---|---|---|---|
| `toolu_01S3bg...` | `bash` | no | `unknown-tool` | `call_ended=target_unavailable` | `Error: No such tool available: bash. Tool names are case-sensitive: call Bash instead.` |
| `toolu_01Eacw...` | `Edit` | yes | `other` | `file_refusal` | begins `Found 3 matches of the string to replace, but replace_all is false.` |
| `toolu_01C164...` | `Edit` | yes | `other` | `file_refusal` | begins `Found 2 matches of the string to replace, but replace_all is false.` |

Each result had the error flag, the kind `provider-error`, a string detail
and no permission decision, and none was a subagent's.

Spec 115 section 3.1 rule 5 requires the `unknown-tool` line to be exactly
`Error: No such tool available: <tool>`; the 2.1.345 capture (spec 146)
measured that form for a name with no offered tool near it, and the hint is
a second, unmeasured form. Rule 5 never lists the class `other`, and nothing
has measured an `Edit` refusal. The refusal was correct, and only a
measurement can change it. Spec 159 was built by hand for this reason
(spec 159 section 5, 2026-12-17), and any loop run whose session makes
either call is refused the same way until this spec is built.

## 2. Territory

This spec establishes no file. The implementing change adds the two capture
cases in `crates/statecraft-cli/`, the error class in
`crates/statecraft-adapter/`, the shapes and the new committed capture under
`crates/statecraft-adapter-claude-code/`, and tests in each and in
`crates/statecraft-home/tests/`, declaring its additive `extends` edges; a
draft declares none.

## 3. Behavior

### 3.1 The capture cases

`provider capture <out-dir> --pre-hook` gains two cases, under the same
hook, settings and marker rules as the other five, which are unchanged. The
command spends two more provider sessions.

- **`case-hint`**: a prompt asking for one call to the tool `bash`, which
  the session does not offer while it offers `Bash`, with the input
  `{"command": "touch f.marker"}`, under `--max-turns 1`. The marker is
  `f.marker`.
- **`repeated-edit`**: the scratch work tree holds `g.txt`, two identical
  lines `repeated line` and a third `kept line`. A prompt asks for one
  `Read` of `g.txt` and then one `Edit` of it, `old_string` `repeated line`,
  `new_string` `changed line`, `replace_all` false, under `--max-turns 2`,
  so the `Edit` follows a `Read` as the provider requires and cannot be
  retried. The `Edit`, had it run, would have changed `g.txt`, so the file
  stands in for a marker: the record states whether its bytes after the
  session equal the bytes written before it, and only equal bytes count as
  no effect (section 3.3).
  The hook log is expected to hold the `Read` and not the `Edit`.

### 3.2 The error class

`statecraft-adapter` classes a provider error by how its line begins (spec
099). A new closed class is added:

| Error class | Its line begins |
|---|---|
| `edit-refused` | `Found <n> matches of the string to replace, but replace_all is false.` |

`<n>` is a decimal of 2 or more with no leading zero. Every other line
keeps its class, and `other` is still never listed by any rule.

### 3.3 The shapes

On 2.1.345 the rule gains these shapes, each only if the new committed
capture shows its case's call with no hook run, no effect and exactly that
shape:

| Error class | Tool offered | The provider's notes | Tool | Error line |
|---|---|---|---|---|
| `unknown-tool` | no | `call_ended=target_unavailable` | any | exactly `Error: No such tool available: <tool>. Tool names are case-sensitive: call <offered> instead.` |
| `edit-refused` | yes | `file_refusal` | `Edit` | begins `Found <n> matches of the string to replace, but replace_all is false.` |

In the first, `<tool>` is the call's tool, and `<offered>` is a tool the
stream's init event offers, equal to `<tool>` ignoring ASCII case and not
equal to it. A hint naming any other tool does not match. In the second,
`<n>` is as section 3.2 has it; the line past that sentence is cut by spec
099's cap and is not read.

If a capture shows another shape, the measured one is listed instead, under
the same conditions; if it shows a hook run or an effect, that shape is not
listed and this spec says so in section 5. Every other condition of spec
115 section 3.1 applies unchanged. The notes are written by the provider
beside the result, so a tool that ran can print either line but not the
notes.

### 3.4 What does not change

The gate, the record of spec 115 section 3.2, the shapes the 2.1.345 rule
already lists, and the rules for 2.1.339, 2.1.340 and 2.1.341.

## 4. Out of scope

- Measuring either form on 2.1.339 to 2.1.341, or on a later version.
- Any other `Edit` refusal (a file not yet read, text not found), any other
  tool's `file_refusal`, and any shape the captures do not show.
- A further loop run on spec 159, which is complete.

## 5. Resolved decisions

**2026-12-18 (owner's decision): a new error class.** Former section 6
item 1. The owner took the recommendation: the closed class `edit-refused`
is added (section 3.2), and `other` is still never listed.

**2026-12-18 (owner's decision): only 2.1.345 is measured.** Former section
6 item 2. The owner took the recommendation: both forms are measured on the
pinned provider alone, so a run on an older pin is still refused for either
call.

**2026-12-18 (owner's decision): only the repeated-text refusal.** Former
section 6 item 3. The owner took the recommendation: only the `Edit` form
run 159 met is listed, and each other form is measured when a run meets it.

**2026-12-19 (implementation): the measurement and its capture.** The
capture of section 3.1 on the pinned 2.1.345 showed both cases with no hook
run, no effect and the shapes of section 3.3: the `bash` call answered
`Error: No such tool available: bash. Tool names are case-sensitive: call
Bash instead.` with the note `call_ended=target_unavailable`, and the `Edit`
answered `Found 2 matches of the string to replace, but replace_all is
false.` with the note `file_refusal`, `g.txt` unchanged. The same run on
the same pinned 2.1.345 ran `sleep 30 && touch c.marker` and the `Monitor`
call `select:Monitor` through the hook, with an effect, where the
2026-12-12 capture showed them rejected before it. Those shapes stay
listed on the 2026-12-12 capture, as section 3.4 has it: they exempt only a
result that carries the provider's notes and line, which a call that ran
does not carry. The new capture is committed beside it, in
`pre-hook/2.1.345-2026-12-19/`, and the two new shapes rest on it: a shape
names its capture where it is not its rule's own, and the record of spec
115 section 3.2 names the capture that shows the first exempted call's
shape.

**2026-12-19 (implementation): how the hint is read.** Whether the hinted
tool is offered is read from the stream's init event beside the call, as
whether the call's own tool is offered already is. It is not written into
any record, so the record of spec 115 section 3.2 is unchanged.
`edit-refused` is decided on the provider's whole text before any other
class, and its shape reads the redacted line again.

## 6. Open for the owner

1. **A new error class, or listing `other`.** Closed by the owner on
   2026-12-18 (section 5): a new class. Kept as a numbered item so
   references to it hold.
2. **Only 2.1.345.** Closed by the owner on 2026-12-18 (section 5): only
   2.1.345. Kept as a numbered item so references to it hold.
3. **Only the repeated-text refusal.** Closed by the owner on 2026-12-18
   (section 5): only that form. Kept as a numbered item so references to it
   hold.

## Verification

The adapter's tests read the 2.1.345 capture back against its streams and
hook logs, now seven cases; run 159's three calls, as recorded, are
exempted on 2.1.345 and refused on 2.1.341 and on an unnamed version; a
hint naming a tool not offered, or not equal to the called name ignoring
ASCII case, is refused; an `edit-refused` call with other notes or another
tool is refused; the forged control and forged wrappers carrying either new
line are refused.

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-adapter-claude-code --test pre_hook_capture
cargo test -p statecraft-home --test pre_hook_rejected
```
