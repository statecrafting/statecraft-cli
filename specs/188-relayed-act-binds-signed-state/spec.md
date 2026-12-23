---
id: "188-relayed-act-binds-signed-state"
title: "A relayed act is held to what the person signed: an allow to the call, a halt or resume to the signed head"
status: draft
implementation: pending
created: "2026-12-22"
summary: >
  Amends specs 080, 121 and 126. A relayed allow signs the attempt, the held
  call and its input digest, and the host uses none of them: it passes the run
  and the question id. run answer gains three expected-state operands and a
  relayed allow always passes them. The host refuses a relayed allow of a
  question whose tool name it would publish as withheld. Pause, stop and
  resume take the halt head from the signed subject alone. Deny still needs
  only the run and the question. Land and hold belong to specs 183 and 186.
amends:
  - "080-work-order-and-questions"
  - "121-host-mode-and-hub-login"
  - "126-expected-state-operands"
depends_on:
  - "080-work-order-and-questions"
  - "121-host-mode-and-hub-login"
  - "126-expected-state-operands"
  - "129-inbox-publisher"
obligations:
  - id: "R-1"
    kind: requirement
    text: "run answer accepts --expect-attempt, --expect-question and --expect-input, each compared as an exact string with the recorded question before any other refusal of the answer, and again by the writer that appends the answer, in the same hold as the append; a mismatch is refused stale-attempt, stale-question or stale-input, exit 2, and no answer is recorded."
    anchor: "3-1-run-answer-takes-expected-state"
  - id: "R-2"
    kind: requirement
    text: "A relayed call.allow passes all three operands from its signed subject's attempt, call and input, and from nowhere else; one that is absent is refused expectation-missing and one present in another form body-invalid, and nothing is invoked."
    anchor: "3-2-the-relayed-allow"
  - id: "R-3"
    kind: requirement
    text: "Before it invokes a relayed call.allow the host reads the open question's tool name from its own record and refuses tool-withheld when the publisher would send that name as withheld, question-not-open when the run holds no such open question, and question-unreadable when it cannot read; nothing is invoked."
    anchor: "3-3-a-tool-the-phone-was-not-shown"
  - id: "R-4"
    kind: requirement
    text: "A relayed call.deny needs the run and the question id only, and is refused for no other member of its subject, absent, malformed or different."
    anchor: "3-4-the-relayed-deny"
  - id: "R-5"
    kind: requirement
    text: "A relayed repository.halt or repository.resume takes --expect-halt from its signed subject's halt_head alone; one without it is refused expectation-missing whatever the relayed body's expect member holds, and nothing is invoked."
    anchor: "3-5-the-halt-head"
  - id: "I-1"
    kind: invariant
    text: "run answer given no expectation operand records the same answer, writes the same request bytes and answers the same as before this spec, and an answer's record never carries the operands."
    anchor: "3-1-run-answer-takes-expected-state"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.8's table gives the result that row names."
    anchor: "3-8-scenarios"
    inputs:
      - "crates/statecraft-host/tests/relay.rs"
      - "crates/statecraft-cli/tests/relay_expect.rs"
---

# 188: A relayed act is held to what the person signed

## 1. Purpose

A person who allows a call on the phone signs a repository, a run, an attempt,
a question, a call and an input digest (platform spec 009 section 3.2). The
host reads two of them: `argv` in `crates/statecraft-host/src/relay.rs` passes
the run and the question id. If the cell showed one call under the id of
another, the person signed the first and the host allows the second.

Two more gaps are in the same place. The publisher sends a tool name it cannot
print as `withheld`, and the host would still run an allow the person gave
without knowing the tool. And `expected` takes a halt head the signed subject
lacks from the relayed body's `expect` member, which nobody signed; spec 121
section 3.6 rule 3 allows it, for resume, which grants, as well.

## 2. Territory

The relayed-act table in `crates/statecraft-host/`, the answer path in
`crates/statecraft-run/` and its verb. No unit is claimed.

## 3. Behavior

Sections 3.1 to 3.5 read as section 6 recommends; each choice is the owner's.

### 3.1 `run answer` takes expected state

What the host holds is the question record (spec 080 section 3.4): one ledger
record, subject `question`, for one run and attempt. It never changes, and its
id is raised once per repository.

| Operand | Compared with | Form | Reason |
|---|---|---|---|
| `--expect-attempt <n>` | the attempt the question holds | decimal | `stale-attempt` |
| `--expect-question <record-hash>` | the hash of the question's record | `sha256:` and 64 lowercase hex, as `record events` gives `recordHash` | `stale-question` |
| `--expect-input <digest>` | the record's `call.inputDigest` | 64 lowercase hex, no prefix, as recorded | `stale-input` |

1. Each is optional at a desk, and given at most once, anywhere before
   `--note`. Spec 126's rules for a missing value, a repeat and the refusal's
   body (`expected`, `current`, error kind `stale`, exit 2) apply.
2. They are compared in the table's order and before the other refusals, for a
   question that is recorded for the run, open or not. A question that is not
   recorded for the run is `question-not-open`, as today.
3. `run answer` compares before it queues or appends. While a run is live the
   answer is queued, so the request carries the operands and the supervisor
   compares again in the hold in which it appends. A mismatch there records no
   answer: the request is taken away and reported as any refused answer is.
4. The answer's record keeps its members. The operands are in the request
   only, so an older reader still reads the record.

Spec 126 section 4 leaves `run answer` out because the question id is the
binding. That holds for a person at a desk, who reads the question from the
record. It does not hold for one who was shown the question by another
machine, and that bullet now reads so.

### 3.2 The relayed allow

The allow row of spec 121 section 3.6 becomes:

`run answer <path> <run-id> <question-id> allow <operator> <reason>
--expect-attempt <n> --expect-question <h> --expect-input <d>`

| Signed member | As the host published it (spec 129) | Passed as |
|---|---|---|
| `attempt`, an integer | the item's `source.attempt`, as text | the same number, decimal |
| `call`, `sha256:` and 64 hex | the item's `subject.digest`: the question record's hash | `--expect-question`, unchanged |
| `input`, 64 hex | `detail.inputDigest`, there with a `sha256:` prefix the cell strips | `--expect-input`, unchanged |

The body's `expect` member supplies none of them. A member in any other form,
`input` with a prefix included, is `body-invalid`: one form is accepted, so no
second spelling has to be compared.

**What `call` names.** Platform spec 009's table calls it the "provider call
identity". The built cell signs the question record's hash. The provider's own
identity, `toolUseId`, is in the record and is never published, so no cell
could sign it. Read at platform `origin/main`,
`crates/statecraft-platform/src/phone/cards.rs`. This spec follows the built
cell (section 6 item 2). The hash covers the whole record: provider identity,
tool, input digest and input. A match on it is a match on the call.

### 3.3 A tool the phone was not shown

Just before it invokes a relayed allow, the worker reads `run show` for the
run, finds the question in `openQuestions` and applies to its `toolName` the
test the publisher applies (spec 129 section 3.4; `items::is_word`). A name
that fails it was published as `withheld`, and the allow is refused
`tool-withheld`. What the cell showed is not asked: the host decides from its
own record. The person answers at the desk, where the name is printed, or
denies from the phone.

### 3.4 The relayed deny

A deny passes the run and the question id, as today, and nothing else in its
subject can stop it. The id is signed, is raised once, and its record cannot
change, so the operands would protect nothing the id does not already fix
except a person who was shown the wrong call. For that person the two results
are: with a comparison, a call nobody approved stays held until it expires and
the attempt ends `interrupted`; without it, that call is refused, the session
goes on, and the question the person meant is still open and still listed. A
cell that wants a call denied can deny it without any person (spec 121 section
3.6 rule 4), so the comparison would stop no attack either.

### 3.5 The halt head

Pause, stop and resume take `halt_head` from the signed subject alone. The
form is unchanged: `none` or bare hex, and any other is
`expectation-missing`, as spec 121 section 5 (2026-12-22) has it.

This costs nothing today. Platform spec 009 gives both kinds the subject
`{ repository, halt_head }`, the built cell requires that member to be a digest
or `none` (`subject_fields`, `crates/statecraft-trust/src/human_act/mod.rs`),
and its phone card offers no pause, stop or resume without the head.

### 3.6 Between the comparison and the verb

- **The three operands** are compared by the writer itself, so nothing lies
  between that comparison and the append.
- **The tool name** is read before the verb runs. The record cannot change, so
  the verb's `--expect-question` ties the two reads together.
- **What can change** in between is the question's state: answered at the desk,
  answered by policy, or expired. The verb refuses `question-not-open`.
- **After queueing.** The host answers `ok` when the answer is queued. If the
  supervisor then refuses it, the phone has shown a success that did not
  happen. This is so today, and the operands add almost nothing to it.

**What stays unprotected.**

- The question is the session's own testimony (spec 080 section 3.4), and the
  gate then admits only a call that matches it (section 3.5 there).
- The phone shows the input's digest, not the input.
- A dishonest cell can show any words beside true digests. The host proves
  which call was signed, not what was on the screen. It can still pause, stop,
  hold and deny alone.

### 3.7 Together with specs 183 and 186

Rule 3 of spec 121 section 3.6 gains this at its end:

> **An allow, a pause, a stop and a resume** take their operands from the
> act's signed subject alone, never from the relayed body (spec 188).

Spec 183 says the same of a land, and spec 186 of a hold. Each names only its
own acts, so the three stand in any order of ratification and none repeats
another. Until 183 is built a land still falls back to the body, and until 186
is built a hold does. With all three built the host takes nothing from
`expect`, which stays one of the body's four members. Spec 186's I-1, that
other relayed acts are unchanged, speaks of what 186 changes.

**Order of release.** The worker invokes its own binary, so it and the verb
agree. A supervisor started by an older binary cannot read a request with the
operands: it leaves the file unapplied, so the call stays held and may expire;
it is not allowed. The act's shape does not change and the cell needs none.

### 3.8 Scenarios

| Case | Required result |
|---|---|
| Allow; attempt, call and input are the open question's | `run answer ... allow` with three operands; `ok`; one `allowed` |
| Allow; `call` is another question's record hash | Refused `stale-question`; no answer recorded; the question stays open |
| Allow; `input` is another digest, `call` right | Refused `stale-input` |
| Allow; the subject names another attempt | Refused `stale-attempt` |
| Allow; no `input` in the subject, one in the body's `expect` | Refused `expectation-missing`; nothing invoked |
| Allow; `input` with a `sha256:` prefix, or `attempt` as text | Refused `body-invalid`; nothing invoked |
| Allow; the recorded tool name is 65 bytes long or holds a space | Refused `tool-withheld`; nothing invoked, whatever the cell showed |
| The same question, denied | `run answer ... deny`; `ok` |
| The same question, allowed at the desk | Recorded `allowed` |
| Allow; `run show` cannot be read | Refused `question-unreadable`; nothing invoked |
| Allow; the question was answered at the desk first | Refused `question-not-open`; the desk's answer stands |
| Deny; no `call`, or one that matches nothing | `run answer ... deny` without operands; `ok` |
| A queued request whose operands do not match the record | The supervisor records no answer and takes the request away |
| Resume, pause or stop; no `halt_head` signed, one in `expect` | Refused `expectation-missing`; nothing invoked |
| Pause; the signed head is not the current one | The verb's `stale-halt`, as today |
| `run answer` at a desk with no operand | Unchanged |

## 4. Out of scope

Land (spec 183) and hold (spec 186). Sending the input or a withheld name to
the phone. The heartbeat's `questions`, which carries the tool name as
recorded, without the publisher's test (`crates/statecraft-host/src/state.rs`).
Telling the phone that a queued answer was refused later. Platform spec 009's
wording for `call`, which is the platform's to correct.

## 5. Resolved decisions

None. The drafted answers settle nothing until the owner ratifies.

## 6. Open for the owner

1. **Where is the allow compared?**
   - *(a) In the verb*, by operands, as sections 3.1 and 3.2 say. It costs
     three operands beside a free-text reason, a request member, and
     amendments of specs 080 and 126.
   - *(b) In the worker*, which reads the record and then invokes today's verb.
     It costs one or two members in `run show`, which gives neither digest
     now, and amends spec 121 only. The gap between read and verb is
     harmless while records only grow (section 3.6); it relies on that instead
     of enforcing it.

   Recommendation: (a). The race alone does not decide it. The writer checks
   what it writes, spec 121's rule that the verb decides stays whole, and
   every signed comparison then works one way.
   Consequence: a desk reason that holds one of the three words by itself is
   now read as an operand; and the release note of section 3.7 applies.
2. **What does `call` name?**
   - *(a) The question record's hash*, as every built part does.
   - *(b) The provider's call identity*, as platform spec 009's text says. The
     publisher, the hub's allowlist and the cell would all change to carry it,
     and it binds less than the hash.

   Recommendation: (a). Consequence: platform spec 009's cell of the table is
   wrong until the platform corrects it.
3. **Is a deny held to the signed call?**
   - *(a) No*, as section 3.4 argues.
   - *(b) Only a member that is present and differs refuses it*, so a person
     shown the wrong call denies nothing by mistake.
   - *(c) As allow.* A missing value then keeps a deny from working.

   Recommendation: (a). Consequence: a person shown the wrong call may deny
   another one; that session is told no and goes on without it.
4. **What happens to an allow of a withheld tool?**
   - *(a) The host refuses it.*
   - *(b) It runs*, and the card's `withheld` is the person's warning.

   Recommendation: (a). A person cannot approve what they were not told.
   Consequence: such a call can be allowed only at the desk, and with nobody
   there it is denied or expires.
5. **Do pause, stop and resume keep the unsigned fallback for the halt head?**
   - *(a) None keeps it*, as section 3.5 says: one rule for every act that
     carries expected state.
   - *(b) Pause and stop keep it, resume does not.* They only withdraw, and a
     refused stop leaves work running. An unsigned head there lets the cell do
     nothing it could not do alone.

   Recommendation: (a), because every cell read signs the head and so (b)
   protects no act that exists. Consequence: if a later cell stops signing it,
   its pause and stop are refused `expectation-missing` and the work goes on
   until someone halts it at the desk or the cell is repaired. Under (b) that
   stop would run. Resume without the fallback is recommended either way: it
   grants, and nobody signed that head.

## Verification

```verify:cli
cargo test -p statecraft-host --locked --test relay relayed_state_
cargo test -p statecraft-cli --locked --test relay_expect relayed_state_
```
