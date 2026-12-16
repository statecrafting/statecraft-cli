---
id: "160-run-prompt-records-the-build"
title: "A run attempt's prompt asks the session to record what it built in the body of the spec it implements, so the candidate carries the authoring edit the coupling check requires"
status: approved
implementation: complete
created: "2026-12-14"
summary: >
  Amends spec 085 section 3.1. In a spec-spine repository a change to code
  with no authoring edit to a spec that owns it fails the coupling check
  (C-001). The loop run on spec 156 (2026-12-14) produced a candidate that
  passed its Verification and changed only the test file: run through the
  delivery check, it fails C-001, and in CI it would fail the same way. The
  run prompt says what a session may not edit in a spec, and that it may
  edit the body, but never that it should. This spec adds one sentence to
  the fixed paragraph: record what you built in the body of the spec you
  implement, for example as a dated entry among its resolved decisions.
amends:
  - "085-delivery-completes-the-spec"
extends:
  # Section 2: the FRONT_MATTER paragraph and its test in attempt.rs.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "085-delivery-completes-the-spec"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The fixed paragraph of a run attempt's prompt (spec 085 section 3.1) ends with the sentence of section 3.1 of this spec, and is otherwise unchanged."
    anchor: "3-1-the-sentence"
  - id: "R-2"
    kind: requirement
    text: "A rework attempt's prompt, built from the run prompt, carries the same paragraph."
    anchor: "3-1-the-sentence"
  - id: "V-1"
    kind: verification
    text: "A unit test reads the run prompt and a rework prompt and finds the paragraph ending with the sentence, after the work sentence and spec 084's paragraph."
    anchor: "verification"
    inputs:
      - "crates/statecraft-cli/src/attempt.rs"
---

# 160: The run prompt asks the session to record what it built

## 1. Purpose

A repository that pins spec-spine refuses a change to a code path with no
authoring edit to a spec that owns it (`spec-spine couple`, C-001). The
loop's candidate is judged by that check twice: by the delivery check
`accept` runs (spec 107) and by CI on the pull request.

On 2026-12-14 the loop run `loop-1797268622-54603` built spec 156. The
session changed `crates/statecraft-adapter/tests/witness_sidecar.rs`, the
spec's Verification passed, and the change touched no spec. Run through the
delivery check by hand at the candidate commit, it fails C-001 on that file.
The same candidate with one dated entry added to spec 156's section 5 and
its shards refreshed passes.

The prompt of a `run` attempt (spec 085 section 3.1) tells the session what
it may not edit in a spec and that it "may" edit the body. It never says
the change needs such an edit. A session therefore does not make one, and
the loop, which never reworks a failed acceptance (spec 083), stops.

## 2. Territory

This spec establishes no file. The implementing change edits the
`FRONT_MATTER` paragraph and its test in `crates/statecraft-cli/src/attempt.rs`,
which spec 006 owns, declaring its additive `extends` edge on that crate; a
draft declares none.

## 3. Behavior

### 3.1 The sentence

The fixed paragraph of spec 085 section 3.1 gains one closing sentence:

```
Record what you built in the body of the spec you are implementing, for
example as a dated entry among its resolved decisions: a change to code
with no edit to a spec that owns it is refused by the repository's
coupling check.
```

Spec 085 section 3.1's table classes a dated section 5 entry as
`requirement`, so the edit is acceptable and is not an authority change.
The sentence names the body, not the `## Verification` section, whose prose
edited alone reads as `unknown` and is refused.

A rework attempt's prompt is built from the run prompt (spec 082), so it
carries the sentence too.

### 3.2 What it does not change

Like the paragraph it joins, the sentence is advice and bounds nothing:
acceptance reads the candidate's diff whatever the session was told
(spec 005 section 3.3). A repository without a coupling check loses
nothing by the sentence; the edit it asks for is a record of the work.

## 4. Out of scope

- Making `accept` or the loop add the edit itself. An edit the supervisor
  writes would be the supervisor's account of the work, not the session's.
- The delivery check's reading of a supervisor-recorded candidate, which
  #756 changes in the environment manifest.

## 5. Resolved decisions

- 2026-12-14, owner's decision: the loop agent is told to record its work
  in its spec, as a hand build does, so a candidate carries the authoring
  edit the coupling check requires.

**2026-12-16: built.** `FRONT_MATTER` in
`crates/statecraft-cli/src/attempt.rs` ends with the sentence of section
3.1, and the rest of the paragraph is unchanged. The rework prompt needs no
change of its own: spec 082's `Rework::prompt` appends its block to
`run_prompt`, so it carries the paragraph. The unit test
`the_run_and_rework_prompts_end_the_paragraph_with_the_record_sentence`
builds both prompts and checks the order and the closing sentence.

**2026-12-14 (owner's decision): the wording.** Former section 6 item 1.
The owner took the recommendation: the sentence of section 3.1, which names
the resolved decisions as the usual place without assuming a section
number.

## 6. Open for the owner

1. **Wording.** Closed by the owner on 2026-12-14 (section 5).
   Recommendation: the sentence of section 3.1; consequence:
   it names the resolved decisions as the usual place without assuming a
   section number, which differs between repositories.

## Verification

A unit test reads the run prompt and a rework prompt and finds the
paragraph ending with the sentence.

```verify:cli
cargo test -p statecraft-cli --locked --lib the_run_and_rework_prompts_end_the_paragraph_with_the_record_sentence
```
