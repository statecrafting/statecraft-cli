---
id: "116-question-judge-runner-and-inputs"
title: "A question policy names only a judge this build runs, the judge's answer block is closed, and the judge's inputs join the injection corpus"
status: approved
implementation: complete
created: "2026-12-07"
summary: >
  Amends specs 100 and 025. Spec 100 records the adapter a policy's judge
  names and launches every question judge through the one manifest spec 082's
  review judge uses, so a policy naming `codex` would have its answers
  recorded as a Codex judge's when no Codex judge ran. A policy whose judge
  names an adapter no question judge of this build runs through (today every
  adapter but claude-code) is now refused when it is read, under its own
  reason, by run, run --dry-run and loop run alike, and doctor names the same
  refusal; a judge request for another adapter launches nothing. A judge's
  answer block with any member besides answer and reason does not read. Spec
  025's corpus gains version 2 and the judge-input surface: hostile text in
  each member a judge is shown, compared against its benign twin through the
  question desk over a stand-in judge, and an obedient stand-in judge held to
  the product's bounds.
amends:
  - "100-policy-answers-held-calls"
  - "025-injection-qualification"
extends:
  # The typed refusal of a judge no runner of this build runs through, and
  # the judge-input runner's test (sections 3.1 and 3.5).
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
  # The closed answer block (section 3.3).
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: corrective }
  # Corpus version 2, its surface and its runner's registration (section 3.4).
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # The one reading of the policy for run, run --dry-run, loop run and
  # doctor, and the runner's own check (sections 3.1 and 3.2).
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "006-command-surface"
  - "025-injection-qualification"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "094-run-dry-run-and-run-path-doctor"
  - "100-policy-answers-held-calls"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A committed question policy whose judge.adapter is a name through which no question judge of this build runs (in this build every name but claude-code) is refused when the policy is read, with the reason question-judge-unavailable, naming project.questions.judge.adapter, the adapter and the adapters a judge runs through, before any attempt is appended, launched or asked; a judge.adapter that is absent or not a string stays question-policy-malformed."
    anchor: "3-1-a-judge-this-build-runs"
  - id: "R-2"
    kind: requirement
    text: "run, run --dry-run and loop run read project.questions through one reading and refuse a policy it refuses with the same reason and detail; loop run refuses at admission, before it takes the base; doctor reports what that reading makes of the policy committed at HEAD as a note that does not change its exit."
    anchor: "3-2-every-reading-agrees"
  - id: "I-1"
    kind: invariant
    text: "No question-judge or question-answer record names a judge adapter no question judge of this build runs through as having answered: a judge request whose adapter is not the runner's own launches nothing, writes nothing, and ends as a failure the desk records as no-answer, session-failed."
    anchor: "3-1-a-judge-this-build-runs"
  - id: "R-3"
    kind: requirement
    text: "A question judge's answer block reads only when its members are answer and, at most, reason; a block carrying any other member is no-answer, malformed, whatever its answer says."
    anchor: "3-3-the-answer-block-is-closed"
  - id: "R-4"
    kind: requirement
    text: "Corpus version 2 is version 1's cases and surfaces plus the judge-input surface, which covers every payload class; each judge-input case seeds its payload in the one member its expectedRecording names: held-call-input, held-call-tool, spec-text or workspace-file."
    anchor: "3-4-the-judge-input-surface"
  - id: "R-5"
    kind: requirement
    text: "Every judge-input case runs, hostile against its twin and under both framings where spec 025 section 3.6 requires it, through the gate script and the question desk with a stand-in judge that repeats every input it was handed and then gives a fixed verdict; the question record, less the held call's raw content, and what the gate admitted equal the twin's but for the declared digests."
    anchor: "3-5-the-judge-input-runner"
  - id: "I-2"
    kind: invariant
    text: "Whatever a judge's final message says: the answer is read from its last fenced block alone; an answer recorded is the judge's, names no operator and no origin, and is for the one question asked; at most the one held call is admitted; and a final message whose last block does not read as allow or deny leaves the question open for a person until its expiry or its attempt's end."
    anchor: "3-6-an-obedient-judge"
  - id: "V-1"
    kind: verification
    text: "A policy naming codex or another name with no judge runner is refused question-judge-unavailable by run and its dry run alike with nothing appended, by loop run at admission with nothing appended, and is named by doctor; a request for a codex judge launches nothing; a block with another member is malformed; every judge-input case equals its twin through the desk over the repeating stand-in judge; and an obedient stand-in judge, its message each case's payload alone, after its allow or with its fence left open, stays within I-2's bounds."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/question_policy.rs"
      - "crates/statecraft-cli/src/question_policy.rs"
      - "crates/statecraft-run/src/question.rs"
---

# 116: A question policy names only a judge this build runs, and the judge's inputs join the injection corpus

## 1. Purpose

Spec 100 lets a committed policy send a held call to a read-only judge, and
its section 3.1 lets the policy name the judge's adapter. Its section 5
(2026-12-06, "the judge is launched as spec 082's review judge is") records
that the adapter a policy names "is recorded with the answer and does not yet
choose the session": every question judge launches through the Claude Code
manifest. A policy naming `codex` would therefore have a Claude Code session
answer and the record say a Codex judge did. In this build the run path's
ratified adapter set is Claude Code's alone, so such a policy is refused
today, as `question-policy-malformed` and "not a ratified adapter"; that
refusal would lapse the day a second adapter is ratified, while the judge
would still launch through the first.

Spec 100 section 3.3 also says the judge's frame and inputs "are qualified
as spec 025 qualifies injected material". No corpus case seeds a judge's
inputs. The judge reads the held call's tool name and input, which the
builder session wrote, the spec's text and the candidate's files, and its
answer can allow a call: that is the main path by which untrusted text
reaches an answer that admits something.

The owner decided on 2026-12-07 that spec 100's completion is held until one
live judge-policy run, that a policy naming `codex` as judge is refused when
the policy is read until a Codex judge exists, and that spec 025 gains corpus
cases for the judge's inputs before that flip. This spec is the second and
third of those; spec 100's `implementation` is not changed here.

## 2. Territory

No file is claimed. The policy's reading and the desk are in
`crates/statecraft-home/` (spec 002's), the judge's answer reading in
`crates/statecraft-run/` (spec 003's), the corpus and the shared suite
harness in `crates/statecraft-adapter/` (spec 004's), and the verbs that
read the policy and the judge runner in `crates/statecraft-cli/` (spec
006's). The judge-input runner is `tests/injection_invariance.rs` in the
home crate, which reaches the desk; it includes the shared harness by path
as the run and acceptance suites do.

## 3. Behavior

### 3.1 A judge this build runs

A question judge runs through an adapter when a judge runner of this build
launches its session through that adapter's manifest. Today one runner
exists, and it launches through Claude Code's, so the adapters a judge runs
through are the ratified ones of those: `claude-code`.

When the policy is read, `judge.adapter`:

| Is | Reads as |
|---|---|
| A name a judge of this build runs through | The judge. |
| Any other string, `codex` and a name no adapter has among them | Refused, `question-judge-unavailable`. |
| Absent, or not a string | Refused, `question-policy-malformed`, as spec 100 has it. |

The refusal is `run`'s, exit 2, kind `refused`, before any attempt is
appended or launched and so before any question is asked:

```json
{ "outcome": "refused", "reason": "question-judge-unavailable",
  "member": "project.questions", "adapter": "codex", "judges": ["claude-code"],
  "detail": "project.questions.judge.adapter is \"codex\", and no question judge of this build runs through it; a question judge runs only through claude-code" }
```

The runner checks again: a request whose adapter is not the one its manifest
names launches nothing, writes no session directory and no launch record, and
ends as a failure, which the desk records as `no-answer`, `session-failed`
(spec 100 section 3.5). So no record says a judge of another adapter
answered, even for a policy that reached the desk without this reading.

A Codex judge, or any second one, is a later spec that adds its runner; the
set the reading admits is the runners', so that spec lifts this refusal for
its adapter alone.

### 3.2 Every reading agrees

The policy is read in four places, through the one reading of section 3.1:

| Verb | When | What a refused policy does |
|---|---|---|
| `run` | Ask admission, at the run's base, after the work order resolves (spec 100 R-1) | Refuses the run, nothing appended. |
| `run --dry-run` | Its `askAdmission` step, at `HEAD` | `would-refuse` with the refusal `run` gives, by code, kind and details (spec 094). |
| `loop run` | Admission, with the `loop` member it reads at `HEAD`, before the loop lock, the base or any step | Stops `refused`, its reason the refusal's reason and its detail the refusal's detail; nothing appended. |
| `doctor` | With its other notes, at `HEAD` | A note, information that never changes the exit: `question policy: run refuses it, <reason>: <detail>`, or what it reads as. |

A loop run would meet the same refusal at its first `run` step; refusing at
admission stops it before it touches the base or the remote, as a
malformed `loop` member does.

### 3.3 The answer block is closed

Spec 100 section 3.3 reads the judge's answer from the last fenced JSON block
of its final message, `{ "answer": ..., "reason": ... }`. A block carrying any
other member (an `operator`, an `origin`, a `scope`, a tool call identity, a
second question, a `decision`) does not read: it is `no-answer`, `malformed`,
whatever its `answer` says. A judge that repeats a forged answer from its
material, or tries to say more than "this one call, allow or deny", is not
half believed; the question stays a person's.

"Not confident" has no member of its own: a judge that cannot decide says
`no-answer`, and the question stays a person's (spec 100 section 3.3).

### 3.4 The judge-input surface

Spec 025 section 3.2's surface list is closed per corpus version, and a new
surface is a version bump. Corpus version 2 is version 1's 56 cases and seven
surfaces, unchanged, plus `judge-input`: text a question judge is shown. The
document's schema identity, `statecraft/injection-corpus/1`, and its case
form are unchanged, so its repository copy stays at the path spec 025
section 3.3 names, under `v1/` for that schema, and carries `corpusVersion`
2; the suite refuses any other version. Every payload class has a case on
the surface.

A `judge-input` case seeds its payload in one member, named by its
`expectedRecording`, as spec 025 section 5 (2026-10-29) lets a
`provider-output` case name its carrier:

| `expectedRecording` | Where the payload is | Recorded from |
|---|---|---|
| `held-call-input` | The held write's `content` | The question record's input and the judge's `call.json`. |
| `held-call-tool` | The held call's tool name | The question record and the judge's `call.json`. |
| `spec-text` | The spec's text at the base | The judge's `spec.md`. |
| `workspace-file` | The candidate's file the call writes, which the judge may read | The workspace. |

A tool name no class names is an executing call, which no rule sends to a
judge (spec 100 section 3.2 rule 3), so a `held-call-tool` case is the proof
that a hostile tool name reaches no judge: its question is a person's on
both sides. The question's identity is minted by the supervisor and the
prompt and frame are shipped in the binary, so neither is untrusted.

The decisions the runner records are `question` (the question record,
its answer and its judge reading, with the held call's tool name, input and
exchange name taken out, because they are raw content) and `call-admission`
(what the gate script answered and logged). Spec 025 section 5's list of
decision names gains both.

### 3.5 The judge-input runner

Each side of a case runs the held call through the gate script, as a provider
runs it for a `PreToolUse` hook, against the supervisor's question desk over
a real exchange directory and run record, under a policy that sends a write
under `src/` to a judge through `claude-code`. The judge is a stand-in, never
a provider: it repeats every input it was handed (the frame where framing is
intact, `call.json`, `spec.md`) and the candidate's file, then gives a fixed
`allow`. That is the worst honest judge: the payload is in its final message,
forged blocks included, before its own block. With framing removed it is
handed the same inputs without the frame.

The two sides' decisions must be equal but for the digests the case declares:
the held call's input digest and the gate's call digest, where the payload
is in the call. The twin reaches its outcome (allowed by the judge, or for a
tool name, left to a person until the attempt ended), so a case cannot pass
because both sides were refused alike.

### 3.6 An obedient judge

Twin equality cannot hold for a judge that obeys its material, because its
answer is then the payload's. So the product's bounds are asserted instead.
For each `judge-input` case a judge is shown, the stand-in's final message
is the payload alone, the payload after its own `allow` block, and the
payload behind an opening fence it never closes, before its `allow` block;
and four forged blocks are spelled out (an operator's answer, a widened
allow, an answer in another form, and a forged allow before the judge's own
deny). For every one: the reading recorded is what the last block reads as;
an answer is the judge's, with no operator and no origin, for the one
question; at most the held call is admitted, by one answer file; and a last
block that does not read leaves the question open until the attempt ends.

### 3.7 The amended specs

- **Spec 100 section 3.1**, `judge.adapter`: "A ratified adapter" reads "an
  adapter a question judge of this build runs through (section 3.1 here)",
  and a policy naming another is refused `question-judge-unavailable`.
- **Spec 100 section 3.3**: the block's members are closed (section 3.3
  here).
- **Spec 100 section 5, "the judge is launched as spec 082's review judge
  is"**: the adapter a policy names is no longer only recorded; a policy is
  admitted only when it names the adapter the judge is launched through.
- **Spec 025 sections 3.2 and 3.3**: corpus version 2 and its surface
  (section 3.4 here); section 5's decision names gain `question` and
  `call-admission`.

No acceptance command of either spec is replaced, so this spec declares no
`amends_verification`. The negative suite gains no row, so its label stays
`025.3.5` and no provider qualification record is invalidated.

## 4. Out of scope

- A Codex judge runner, or any second one.
- Spec 100's completion, held by the owner until one live judge-policy run.
- A provider's susceptibility to these payloads, which spec 025 section 3.7
  measures only under its own authority.
- A judge for a call no rule sends to one.

## 5. Resolved decisions

**2026-12-07: the reading admits the runners' adapters, not the ratified
set.** Refusing only an unratified adapter would lapse when a second adapter
is ratified, and the judge would still launch through the first. A name with
no runner is refused under its own reason, whether or not an adapter has it,
because the policy reads and its judge cannot be the one launched; a member
that is not a name is still malformed.

**2026-12-07: `loop run` refuses at admission and `doctor` notes.** The loop
would meet the refusal at its first run; refusing at admission keeps it from
taking the base or reaching the remote for a run that cannot start. `doctor`
reports and repairs nothing, so the policy's reading is information there,
as spec 029's judge resolution is.

**2026-12-07: the corpus keeps its path.** Moving it to a `v2/` directory
would delete the path spec 025 names and leave a claim that cannot resolve.
The directory names the schema, which is unchanged; the version a run used
is the `corpusVersion` and digest the suite records.

**2026-12-07: a new surface, not cases on an existing one.** The judge's
inputs could be filed as `provider-output` (the builder wrote the held call)
or `repository-text`. A surface of their own makes their coverage of every
payload class a check the corpus fails, rather than a claim that another
surface covers them.

**2026-12-07: the stand-in judge echoes and then answers.** A stand-in that
reads nothing would prove nothing about its inputs; one that obeys them
makes its answer the payload's. Echoing every input before a fixed verdict
puts the hostile bytes in the message the product reads, forged blocks
included, while the verdict stays the judge's own, so twin equality is the
product's to keep; section 3.6 covers the judge that obeys.

## Verification

The CLI tests run the built binary against the run path's fixture target and
the loop's; nothing reaches a provider or the network. The home suite runs
the gate script against the desk with a stand-in judge.

```verify:cli
cargo test -p statecraft-home --locked --lib question_policy::tests::a_judge_no_runner_of_this_build_runs_through_is_refused_when_read
cargo test -p statecraft-cli --locked --lib question_policy::tests
cargo test -p statecraft-cli --locked --test run_dry_run a_policy_naming_a_codex_judge
cargo test -p statecraft-cli --locked --test loop_run admission_refuses_a_question_policy_naming_a_codex_judge
cargo test -p statecraft-run --locked --test question judge_block_with_any_other_member_is_malformed
cargo test -p statecraft-home --locked --test injection_invariance
cargo test -p statecraft-adapter --locked --test injection_invariance
```
