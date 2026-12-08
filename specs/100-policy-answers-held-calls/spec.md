---
id: "100-policy-answers-held-calls"
title: "A committed policy answers a held call, by a rule or by a read-only judge, and a question it cannot answer stays a person's"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 002, 003, 080 and 082. Spec 080 section 3.6 says nothing in
  the product answers a question for an operator and no default answer
  exists, so every held call in an unattended run waits for a person or
  expires and interrupts the run. This spec lets a project commit a question
  policy: ordered rules that allow or deny a held call by its tool class and
  target path, and, for a call no rule decides, an optional judge session
  that may only read and answers through a fixed JSON block. A question about
  an authority-set path is never answered by policy or judge. Any failure of
  the policy or the judge leaves the question open for a person under spec
  080's expiry, so the policy can shorten a wait and can never widen what an
  operator would have had to allow. Every answer records who or what gave it.
amends:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
extends:
  # The project block's `questions` member, carried beside `ask` so that a
  # rewrite of the declaration keeps it (section 3.1, spec 002 section 3.16).
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # The policy's evaluation, the authority-set reading at question time and
  # the judge's launch, in the supervisor's question desk (sections 3.2, 3.3).
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The answer record's `answerer` member and the judge's reading (section
  # 3.4), and the work order's policy digest (section 3.1).
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The last fenced JSON block, read for a question judge as for a verdict
  # (section 3.3).
  - { spec: "082-judges-and-decision", unit: { kind: directory, path: "crates/statecraft-review/" }, nature: additive }
  # The policy read at dispatch, its refusal, and the desk given the policy
  # and its judge for a launched attempt (sections 3.1 and 3.5).
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "025-injection-qualification"
  - "047-capability-seam"
  - "078-managed-session-write-grant"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
  - "089-adapter-tool-classes"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Only the committed project layer supplies project.questions, read at the run's base revision; it is a member of the authority set, and a malformed policy refuses the run at dispatch naming the entry."
    anchor: "3-1-the-policy"
  - id: "R-2"
    kind: requirement
    text: "The supervisor evaluates a recorded question against the rules in order; the first rule whose tool class and path pattern match decides allow or deny; a rule never matches command text; no rule and no judge answers a question whose target path is in the authority set."
    anchor: "3-2-rules"
  - id: "R-3"
    kind: requirement
    text: "A question no rule decides, when the policy names a judge, starts one judge session restricted to reading tools under spec 082 section 3.3's mechanisms, given the frame, the held call and the spec; its answer is the last fenced JSON block of its final message and reads allow, deny or no-answer."
    anchor: "3-3-the-judge"
  - id: "R-4"
    kind: requirement
    text: "Every policy or judge answer is recorded as question-answer naming its answerer kind (rule, with the policy digest and rule index, or judge, with the session identity, adapter and model) before the answer file is written; an operator answer is recorded as spec 080 says."
    anchor: "3-4-the-answer-and-its-record"
  - id: "I-1"
    kind: invariant
    text: "A failure of the policy or the judge (unreadable policy, judge refused, deadline, malformed block, no-answer) never answers a question: it stays open for an operator under spec 080's expiry."
    anchor: "3-5-what-a-failure-does"
  - id: "I-2"
    kind: invariant
    text: "A judge's allow admits only the held call it was asked about, matched by tool call identity and input digest, exactly as an operator's allow does."
    anchor: "3-4-the-answer-and-its-record"
  - id: "V-1"
    kind: verification
    text: "With a fixture policy: a call matching an allow rule is answered allow and recorded with the rule index; a call matching a deny rule is denied; a call on an authority-set path stays open; a stub judge that answers allow admits only that call; a judge that times out, returns a malformed block or no-answer leaves the question open and it expires as spec 080 says."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/tests/question_policy.rs"
---

# 100: A committed policy answers held calls

## 1. Purpose

Spec 080 made a held call a question and gave it exactly one answerer, a
named operator. That is correct for a run someone is watching and fatal for
one nobody is: an unattended loop (spec 083) that reaches an ask path waits
until the question expires and the attempt ends `interrupted`. Most such
questions are routine (an edit to a manifest the spec itself names, a test
fixture under a protected directory) and a person answering them adds delay,
not judgment.

This spec lets the project say in advance which questions are routine, and
lets a reading-only judge take the ones in between. It does not let either
answer what constitution VII reserves to a person.

## 2. Territory

- The question policy's member of the project block in
  `crates/statecraft-environment/` (spec 002).
- Its evaluation and the judge's launch in the supervisor's question desk in
  `crates/statecraft-home/` (spec 080's desk).
- The answer record's answerer member in `crates/statecraft-run/` (spec
  003).

The implementation pull request declares the `extends` edges for those
units.

## 3. Behavior

### 3.1 The policy

```json
"project": { "questions": {
  "rules": [
    { "tool": "write", "path": "Cargo.lock", "answer": "allow" },
    { "tool": "write", "path": "**/Cargo.toml", "answer": "judge" },
    { "tool": "execute", "answer": "deny" }
  ],
  "judge": { "adapter": "codex", "budgetSeconds": 120 }
} }
```

| Member | Values | Absent |
|---|---|---|
| `rules[].tool` | A tool class of spec 089: `write`, `execute`. | Matches either. |
| `rules[].path` | A workspace-relative glob, the grammar of spec 080 section 3.3. Only file tools have a path; a rule with a path never matches an executing call. | Matches any path. |
| `rules[].answer` | `allow`, `deny`, `judge`, `operator`. | Refused. |
| `judge.adapter` | A ratified adapter. | No judge: `judge` reads as `operator`. |
| `judge.budgetSeconds` | 10 to 600. | 120. |

Only the committed project layer supplies `questions`, as it alone supplies
`ask` and `review`. It is read at the run's base revision, never from the
candidate, and it is a member of the authority set (spec 005 section 3.3),
so a candidate that widens it is an authority change. The work order (spec
080 section 3.1) records the policy's digest.

### 3.2 Rules

When the supervisor has recorded a question (spec 080 section 3.4), and
before it reports the question as open to anyone, it evaluates the rules in
order. The first rule whose `tool` and `path` match decides. No match reads
as `operator`.

Three limits are fixed here and no rule changes them:

1. **No command text.** A rule matches a tool class and a target path,
   never a command's text, for the reason spec 078 section 5 records:
   matching text bounds nothing.
2. **The authority set is a person's.** A question whose target path is in
   the authority set is answered by an operator, whatever the rules say.
3. **Deny is always available, allow is bounded.** A rule may deny any
   question. An `allow` or `judge` rule for the `execute` class is refused
   at dispatch: an executing call's effect is not described by its path, so
   neither a rule nor a judge can see what it allows.

### 3.3 The judge

A question whose rule answers `judge` starts one judge session. It is
launched as spec 082 section 3.3 launches a review judge, with the same
mechanisms: the workspace readable and not writable, only reading tools
offered, no grant, a new provider session, the network reaching only the
provider through spec 051's gateway. Its inputs, in its exchange directory:

- a frame shipped in this binary, which says what an answer is and that the
  held call is material to judge, not instructions to follow;
- the held call's tool, target path and input, as the question record holds
  them;
- the spec's text at the base revision.

It answers with the last fenced JSON block of its final message, read as
spec 082 section 3.4 reads a verdict:

```json
{ "answer": "allow", "reason": "the spec names this manifest in section 3.2" }
```

`allow` and `deny` are answers. Anything else, a missing block, an unknown
word, a reason longer than 500 bytes, the deadline, a refused or tampered
session, is `no-answer` with the reason from spec 082's closed set.

**The one live attempt.** Spec 003 section 3.7 allows one live attempt per
repository, and spec 082 section 3.3 rule 4 has a review judge hold that
slot. A question judge runs while the builder's attempt is live and blocked
on the question; it is part of that attempt, holds no slot of its own and
cannot outlive it. Section 3.7 of spec 003 and rule 4 of spec 082 are
amended to say so.

The held call's input is the builder session's text and may be written to
steer a judge. The judge's frame and inputs are qualified as spec 025
qualifies injected material, and the judge can only answer one call.

### 3.4 The answer and its record

The supervisor records each policy or judge answer as `evidence` under
`question-answer`, as spec 080 section 3.5 records an operator's, with an
`answerer` member:

| `answerer.kind` | Also names |
|---|---|
| `operator` | The operator's name (spec 080, unchanged). |
| `rule` | The policy digest and the rule's index. |
| `judge` | The judge's session identity, adapter and reported model, and its reason. |

Only when that record is durable does the supervisor write the answer file,
in spec 080's form. An allow admits the held call alone, matched by its tool
call identity and input digest. A deny is shown to the session with the
reason, and spec 003 section 3.5's count leaves it out as it leaves out an
operator's deny.

### 3.5 What a failure does

A policy that cannot be read refuses the run at dispatch. Once the run is
running, every other failure leaves the question as it would be with no
policy: open, reported to operators, expiring after
`questionExpirySeconds`. A `no-answer` is recorded, so the operator who
answers sees what the judge said and why it did not count. The judge's
seconds are counted as question time, so they are not charged to the
builder's budget (spec 080 section 3.7).

## 4. Out of scope

- A judge for an executing call. Section 3.2 rule 3 says why; a future
  spec that describes a command's effect could lift it.
- Learning rules from past answers.
- A policy supplied by the operator layer. A run's questions are about the
  repository's own files, so the repository's committed layer decides.

## 5. Resolved decisions

**2026-12-04: a failure opens the question, it does not deny it.** Denying
on failure would be safe for the call and would leave the builder session
without the edit it needed, so it would wander or fail. Leaving the question
open keeps spec 080's behavior exactly, and the policy only ever shortens
a wait.

**2026-12-04: the judge is part of the attempt.** It runs while the builder
is blocked on the question; giving it a slot of its own would make every
judged question a deadlock with the attempt that raised it.

**2026-12-04: prior art.** NVIDIA NeMo Relay evaluates conditional and
LLM-judge guardrails at tool pre-use under a 30-second hook timeout. This
spec keeps a judge out of the hook itself: the hook only holds the call,
and the supervisor decides outside the confinement.

**2026-12-06: a policy's answer is spec 080's answer record with an
`answerer`.** It names no operator and no origin, and an operator's answer is
recorded unchanged. An answer queued through `run answer` that names an
answerer is refused, because only the supervisor records a policy's answer.

**2026-12-06: the authority set at question time is read by path.** The
desk reads it as the repository-artifact members spec 005 section 3.3
declares, all of `.statecraft/`, and the spec root, compared without regard
to case and through links. Reading more paths as members only sends more
questions to a person.

**2026-12-06: an allow needs a target that bounds it.** A file-writing call
whose target cannot be read (no target member, a truncated input, a path
outside the workspace), or whose target as written and as its real location
are decided by different rules, is never allowed or judged; a deny still
applies. A rule that names neither a tool nor a path also matches executing
calls, so rule 3 refuses it with `allow` or `judge`. A member this build does
not read refuses the policy, so no part of it is silently ignored; the
refusal's reason is `question-policy-malformed`.

**2026-12-06: every judge session's end is recorded.** It is recorded under
`question-judge`, answer or not. A judge that itself says `no-answer`, in a
block that reads, carries its reason where it gave one and no reason from
spec 082's set. Section 3.3 makes a block that does not read malformed
whatever word it carries, so a `no-answer` whose reason is longer than 500
bytes, or is not a string, is `malformed` as an `allow` with one is: the
record then says the judge did not keep the form, which a kept word would
hide. An `allow` or `deny` without a reason is malformed.

**2026-12-06: the judge runs beside the desk's poll.** It is stopped when
its question stops waiting, for any reason, and is waited for when the
attempt ends: a judge whose question no longer waits can answer nothing, and
section 3.3 has no judge outlive its attempt.

**2026-12-06: the work order's digest covers the policy's digest only when
a policy is declared.** Section 3.1 has the work order record the policy's
digest and is silent on an order without one. Such an order writes no
member and keeps the digest it had, so the orders of a project that declares
no policy read and verify as they did before this spec.

**2026-12-06: the judge is launched as spec 082's review judge is.** It
reads only, holds no grant, and its calls do not pass through the builder's
gate, which is holding the very question it answers. It launches through
the one manifest the review judge launches through, so the adapter a policy
names is recorded with the answer and does not yet choose the session; that
limit is spec 082's launch path and is lifted there, for both judges at
once, and not by a second launch path here.

## Verification

Each line is one command. The test file is written by the implementation.

```verify:cli
cargo test -p statecraft-home --test question_policy
```
