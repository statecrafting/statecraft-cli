---
id: "087-rework-after-failed-delivery"
title: "A delivered pull request the hosted review fails is recorded, held and reworked onto the same branch, and a run keeps one pull request"
status: approved
implementation: complete
created: "2026-12-03"
summary: >
  Amends specs 002, 003, 006, 063, 082 and 083. Spec 082 ends a candidate's local
  life at delivery: once `land open` has begun, every decision verb refuses,
  nothing local records what the hosted review or a required check said of
  the delivered head, and a rework could only be delivered as a second pull
  request. So a pull request the outer gate fails waits for a person. This
  spec adds the three missing parts. `land record` appends what the outer
  gate said of the delivered head. Under a committed policy, `review decide`
  holds a delivered candidate on that record and carries the hosted review's
  findings, and an operator may hold it under any policy. `land open` then
  delivers the reworked attempt as a new commit on the delivered branch,
  whose parent is the delivered head, so nothing is forced and the run keeps
  its one pull request. The attempt bound of spec 082 bounds all of it.
amends:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "063-land-verbs"
  - "082-judges-and-decision"
  - "083-loop-driver"
extends:
  # The outer-result record and its fold, and the redelivery record.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # `land record` reading the outer gate, and `land open` redelivering.
  - { spec: "063-land-verbs", unit: { kind: directory, path: "crates/statecraft-land/" }, nature: additive }
  # The hold on a failed delivery, and `next` after one.
  - { spec: "082-judges-and-decision", unit: { kind: directory, path: "crates/statecraft-review/" }, nature: additive }
  # The `redelivery` member of the project block's `review`.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # The bindings' answers.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "025-injection-qualification"
  - "062-review-verdict-status"
  - "063-land-verbs"
  - "068-finding-severity"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "085-delivery-completes-the-spec"
obligations:
  - id: "R-1"
    kind: requirement
    text: "land record appends an outer result for a delivered head at most once, only when the open pull request's head is the head the delivery record names and the hosted review of that head has ended; it records the review's outcome, its findings and each required check that ended other than in success, and it never writes a result for a head it did not deliver."
    anchor: "3-2-the-outer-result"
  - id: "R-2"
    kind: requirement
    text: "A delivered candidate is held only on a failed outer result for its delivered head: by review decide when the committed redelivery mode is policy, or by a named operator; a land decision is never recorded for a delivered candidate, and with no committed redelivery member no policy holds one."
    anchor: "3-3-the-hold"
  - id: "R-3"
    kind: requirement
    text: "A policy hold on a failed delivery carries exactly the hosted review's findings at or above the blocking severity; a failed delivery with no such finding is held with nothing carried and is not reworked."
    anchor: "3-3-the-hold"
  - id: "R-4"
    kind: requirement
    text: "A redelivery is one commit whose tree is the reworked attempt's accepted candidate and whose parent is the delivered head, pushed without force to the run's delivered branch only while the remote branch head is that delivered head; it opens no pull request, never merges, arms or approves, and a branch that moved refuses it."
    anchor: "3-5-redelivery"
  - id: "I-1"
    kind: invariant
    text: "A run has at most one pull request, and the number of deliveries to it never exceeds the run's attempt bound."
    anchor: "3-5-redelivery"
  - id: "R-5"
    kind: requirement
    text: "A pull request armed before a redelivery is disarmed before the push and is never re-armed by land open."
    anchor: "3-5-redelivery"
  - id: "I-2"
    kind: invariant
    text: "No byte of a hosted finding's summary changes a decision of this product: the rework attempt's intent, work order, posture, acceptance and decision records equal those of a twin whose summaries are inert bytes of the same length, apart from the digest of the findings block."
    anchor: "3-4-the-rework"
  - id: "V-1"
    kind: verification
    text: "A hosted review with findings at the delivered head is recorded once and not for a moved head; with no redelivery member the run reads operator; under the policy mode review decide holds carrying the blocking findings and holds with nothing carried for a failed check alone; the rework is delivered as a fast-forward commit on the same branch with the same pull request, disarmed first when armed; a moved branch refuses; the attempt bound refuses a further rework."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/record.rs"
      - "crates/statecraft-land/src/lib.rs"
---

# 087: Rework after a failed delivered pull request

## 1. Purpose

Spec 082 delivers a landed candidate as a pull request and says the hosted
review, the required checks and the merge queue judge it as they judge any
other. When they judge against it, nothing in the product can respond:

1. No local record holds what the outer gate said. `land record` appends
   only how the pull request ended.
2. No decision can hold the candidate. Spec 082 section 3.6 has every
   decision verb refuse `delivered`, so the decision in force stays `land`
   and `run --rework`, which needs a `hold`, is refused.
3. A rework is a new attempt and a new candidate, and `land open` names the
   branch after the attempt and opens one pull request per candidate. The
   fix could only arrive as a second pull request beside the failed one.

So the loop of spec 083 stops `delivery-failed` and a person reads the
review and pushes a fix by hand. The hosted review's findings have the same
shape as a judge's (spec 068), and a rework already knows how to carry
findings. This spec connects the two, and changes nothing about who may
merge.

## 2. Territory

- `crates/statecraft-land/` (spec 063's, extended): `land record` reading
  the outer gate, `land open` redelivering.
- `crates/statecraft-run/` (spec 003's, extended): one more evidence
  subject and its fold.
- `crates/statecraft-review/` (spec 082's, extended): the hold on a failed
  delivery, `next`.
- `crates/statecraft-environment/` (spec 002's, extended): the `redelivery`
  member.
- `crates/statecraft-cli/` (spec 006's, extended): the bindings' answers.

## 3. Behavior

### 3.1 The policy

The project block's `review` member (spec 082 sections 3.2 and 3.7) gains
one member:

```json
"project": { "review": { "redelivery": { "mode": "policy" } } }
```

| `redelivery.mode` | Meaning |
|---|---|
| `operator` | Only a named operator holds a delivered candidate. This is also what an absent member means. |
| `policy` | `review decide` holds a delivered candidate whose outer result failed (section 3.3). |

Any other value refuses the verb that read it, exit 2, naming the member.
Only the committed project layer supplies it. It is read at the run's base
revision and is a member of the authority set, as the rest of `review` is.
`policy` here requires `decision.mode` of `policy` (spec 082 section 3.7). A
declaration whose `redelivery.mode` is `policy` while `decision.mode` is
`operator` or absent is a malformed policy: every verb that reads `review`
refuses it, exit 2, with the reason spec 082 section 3.11 gives a malformed
policy, naming `redelivery.mode`. Nothing is recorded.

### 3.2 The outer result

A fifth evidence subject joins those of spec 082 section 3.5:

| Subject | Identity | Written by |
|---|---|---|
| `delivery-result` | `delivery-result-NNNNNN` | `land record` |

`land record <path> <run-id>` reads the run's pull request as before. When
it is `merged` or `closed`, nothing here applies. When it is open, the verb
goes on to read the outer gate for the **delivered head**, which is the
head the latest `delivery` record names:

1. The pull request's current head is read. A head other than the delivered
   head is `head-moved`: somebody pushed to the branch. Nothing is appended,
   and the answer names both heads.
2. `review status` at the delivered head is read as spec 062 section 3.3
   reads it. `pending` appends nothing: the review has not ended.
3. The head's required checks are read as `land arm` reads them (spec 063
   section 3.3): each that ended other than in success, with its name and
   its conclusion.
4. If a `delivery-result` record for that head exists, nothing is appended.
   Otherwise one is appended, holding the delivery's identity, the head,
   the pull request, the review's outcome word, the identity of the review's
   check run, its findings, the failed checks, whether a run waits on the
   `statecraft-review-exception` Environment, and one word:

   | `result` | When |
   |---|---|
   | `passed` | The review is `no-findings` and no required check has ended other than in success. |
   | `failed` | The review is `findings`, or a required check ended other than in success. |
   | `unreviewed` | The review is `skipped:<class>` or `absent`, and no required check failed. |

A finding is kept as spec 082 section 3.4 keeps a judge's: the path, the
line or null, the severity read by spec 068 section 3.1's rule, a summary
cut to 500 bytes, at most 50, with the id spec 068 section 3.2 constructs.
The check name it carries is `hosted-review`. A failed check is kept as its
name and its conclusion from spec 063's closed list, and nothing else: no
log is read.

The record is the outer gate's testimony as GitHub returned it to one read
(spec 062 section 3.2 decides which review counts). A check still running
when the review ended is not in it; a later failure of that check is seen
by `land status` as before and is not appended to a result already written.

`land record`'s exit codes are unchanged: 1 for an open pull request,
whatever was appended. Its answer gains `outerResult`, the record's word or
null, and `headMoved`.

### 3.3 The hold

Spec 082 section 3.6 refuses every decision verb once delivery has begun.
That stays true with one exception: a `hold` on a delivered candidate whose
latest delivery has a `delivery-result` of `failed` for its head, and no
decision recorded after that result.

- **`review decide`**, when `redelivery.mode` is `policy`, records `hold`
  with the condition `delivery-failed`, the policy's digest and the
  result's identity. It carries each of the result's findings at or above
  `decision.blocking`; one below it is recorded `not-blocking`. Failed
  checks are named in the record and carry nothing. Under mode `operator`
  it refuses `operator-required`, as spec 082 has it refuse without a
  policy.
- **`review hold`** by a named operator is admitted in that state under
  either mode, with `--finding` selecting among the result's findings as it
  selects among a judge's.
- **`review land`** still refuses `delivered`. A delivered candidate is not
  landed twice.
- A result of `passed` or `unreviewed` admits no hold. `unreviewed` is not
  a finding against the candidate; a person reads why the review did not
  run.

A waiting review-exception does not stop a hold. The exception is the
owner's way to merge over findings, and it stays that: an owner who
approves it before the rework is delivered merges the pull request, and
`land record` then answers `merged`. A project that wants the owner asked
first leaves `redelivery` absent.

`review show` (spec 082 section 3.11) folds the result into `delivery` and
places it:

| State | `next` |
|---|---|
| Delivered, open, no result or a result of `passed` | `land` |
| A result of `failed`, mode `policy`, no decision since | `decide` |
| A result of `failed`, mode `operator`; or a result of `unreviewed` | `operator` |
| Held on a failed delivery with findings carried, under the bound | `rework` |
| Held on a failed delivery with nothing carried, or at the bound | `operator` |

### 3.4 The rework

`run <path> <spec-id> --rework <run-id>` (spec 082 section 3.8) is
unchanged in its conditions and in its bound: the decision in force is a
`hold` that carries a finding, the candidate has not moved, and the run has
fewer attempts than `rework.max_attempts`. The attempt starts from the
run's workspace as the delivered candidate left it, on the run's recorded
base.

The findings block names its source: findings returned by the hosted review
of the delivered pull request. It carries each finding's id, path, line,
severity and summary, and no check log, no review text beyond the summaries
and no pull-request comment.

The summaries are untrusted: a hosted model's words about content a session
wrote. The label and the delimiters around the block protect nothing
(constitution VIII, spec 025 section 3.6). What bounds the text is named
here, with what it leaves open:

| Mechanism | What it enforces |
|---|---|
| The confinement of spec 004 section 3.18 and the deny floor | The rework session writes only its workspace and reaches only the provider, whatever the block says. |
| The work order of spec 080 | The session's authority mode, budget and ask paths are those the run was dispatched under; the block is not an input to any of them. |
| No credential in any session (spec 082 section 3.9) | The session cannot push, arm or edit the pull request. |
| Acceptance, the judges and the decision | The reworked candidate is judged as any candidate is; no finding's text is read by `accept`, by the policy or by `land open`. |
| The generated body (spec 082 section 3.10) | No summary reaches the pull request, so none can become a line another gate reads. |

No decision of this product reads a summary as instruction: the hold reads
each finding's severity and id, and the rest is carried as bytes. The
implementing change proves that as spec 025 section 3.4 proves it for its
surfaces, with a hostile summary and a benign twin of the same length whose
intent, work order, posture, outcome, acceptance and decision records must
be equal apart from the block's digest. The residual is spec 004 section
3.18 rule 12's and the provider's own susceptibility (spec 025 section
3.7): a session may be persuaded to write a worse candidate, which is what
acceptance and the judges then read.

The rework attempt is accepted, judged and decided as any attempt is. The
hosted review's findings are not verdicts and do not hold the new
candidate's decision: the new head gets its own hosted review.

### 3.5 Redelivery

`land open <path> <run-id>` on a run whose latest attempt is decided `land`
and whose earlier attempt was delivered to a pull request that is still
open is a **redelivery**. It checks what spec 082 section 3.9 checks, and
then each of these in order. Each row states what must hold, and the word
`land open` refuses with, exit 2, when it does not:

| Must hold | Refused, when it does not hold |
|---|---|
| The run's pull request is open. | `pull-request-closed`: it merged or was closed |
| The delivered attempt's decision in force is a `hold` recorded on a failed outer result (section 3.3), and the `land` decision is for a later attempt. | `not-held-after-delivery`: no such hold stands between the two deliveries |
| The remote head of the run's delivered branch is the head the latest `delivery` record names. | `branch-moved`: the heads differ, and both are named |
| The deliveries recorded for the run number fewer than `rework.max_attempts`. | `rework-bound`: the run already has that many |

Then, each effect bracketed in the record as spec 082's are:

1. **The commit.** One commit whose tree is the accepted candidate's tree
   of the latest attempt, built as spec 082 section 3.9 builds the first,
   and whose parent is the delivered head. Author, committer and signature
   follow the first delivery's rule. Its message is `statecraft: <run-id>
   attempt <n>` and a line break.
2. **Disarm.** If the pull request is armed, auto-merge is disabled first
   and the answer says `disarmed`, as `land push` does (spec 063 section
   3.4): an arming made for the failed head must not carry to this one.
3. **The push.** The run's delivered branch, the one the first delivery
   created, to `origin`, without force. The commit descends from the remote
   head, so the push is a fast-forward or it is refused.
4. **The body.** The pull request's body is replaced by the body of spec
   082 section 3.10 generated for the latest attempt, with one line added
   after `Statecraft-Run`:

   ```
   Statecraft-Redelivery: <k> after <delivery-result identity>
   ```

   where `<k>` counts this run's redeliveries. The title is unchanged.

No pull request is opened, and none is closed. `land open` does not arm,
merge, approve, re-run a job or comment. A redelivery appends a `delivery`
record as the first did, naming the commit, its parent, the head, the
branch and the same pull request, and the result it answers.

Where the project's completion policy applies (spec 085: a
`review.completion` of `delivery`), completion is decided for the redelivered candidate as it was
for the first, and its commit, when made, follows the redelivery commit:
the reworked tree does not carry the earlier completion edit, so the two
commits together leave the pull request's difference against the base what
a first delivery of this candidate would have shown.

A resumed redelivery behaves as a resumed delivery does: an effect whose
outcome is recorded is not repeated, and one left open is reconciled by
reading the commit, the remote head and the body. A redelivered run
answers `already-delivered` for its latest attempt.

So a run has one branch and one pull request, however many attempts were
delivered to it, and its `delivery` records name each head in order.

### 3.6 Exit codes

| Verb | Change |
|---|---|
| `land record` | None. 1 for an open pull request, with `outerResult` in the answer. |
| `review decide` | 1 when it records the hold of section 3.3; 2 `operator-required` under mode `operator`; 2 `delivered` when no failed result admits a hold. |
| `review hold` | 0 in the state section 3.3 admits; 2 `delivered` otherwise. |
| `land open` | 0 for a redelivery; 2 for section 3.5's refusals. |

### 3.7 The amended specs

- **Spec 002 section 3.16**: the `review` member carries `redelivery`.
- **Spec 003 section 3.3**: one more evidence subject, `delivery-result`.
- **Spec 006 section 3.12**: "no automatic retry" stands; a rework after a
  failed delivery is the invoked verb it was.
- **Spec 063 section 3.9**: `land open` also disables auto-merge and edits
  the body of the pull request it opened, and refuses inside a run attempt
  as before. Founding deferral `F-02` was lifted for `land open` for one
  commit, one push and one pull request. This spec narrows nothing and
  adopts no row: it relies on an entry the founding record already holds,
  in `docs/decisions/00-founding-decisions.md` section 5 under 2026-12-03,
  "`land open` may redeliver to its own pull request", and section 3.5's
  checks are that entry's four conditions: its own branch and pull request
  with the head unmoved, a hold after delivery followed by a later `land`,
  one fast-forward commit and a regenerated body with auto-merge disabled
  first, and the attempt bound.
- **Spec 082 section 3.5**: the fifth subject. **Section 3.6**: the one
  hold admitted after delivery. **Section 3.9**: one candidate gets one
  pull request becomes one run gets one pull request; the branch
  `statecraft/<run-id>/<attempt>` is created by the first delivery and
  reused. **Section 3.10**: the `Statecraft-Redelivery` line. **Section
  3.11**: the placements of section 3.3.
- **Spec 083 sections 3.6, 3.12 and 3.14**: section 3.8 here.

### 3.8 The loop driver

Spec 083's driver enters the land stage through `land record` and reads
`next` after it. With this spec that read can answer `decide`, `rework` or
`operator`, and the driver follows its step table as for any other run. Its
`delivery-failed` stop is then reached only where `land status` reports
`fix` or `hazard` and `next` is still `land`: a failed check with no review
result yet, or a pull request somebody else changed. Its `review-exception`
stop is reached only under `redelivery.mode` `operator`. `nextReason` gains
`delivery-failed` and `delivery-unreviewed` for the two `operator` rows of
section 3.3 that are not a hold. The driver gains no rule of its own.

### 3.9 Observable negative cases

| Case | Required behavior |
|---|---|
| `land record` while the hosted review is `pending` | Exit 1, `open`; nothing appended. |
| `land record` twice after a `findings` review | One `delivery-result`; the second appends nothing. |
| The pull request's head is not the delivered head | `head-moved`; nothing appended; no hold admitted. |
| `review decide` on a failed delivery with no `redelivery` member | Refused, exit 2, `operator-required`. |
| `review decide` under `policy` when only a required check failed | Recorded `hold`, `delivery-failed`, nothing carried; `next` is `operator`; `run --rework` refuses `nothing-to-rework`. |
| `review decide` under `policy` on a result of `unreviewed` | Refused, exit 2, `delivered`. |
| `redelivery.mode` is `policy` and `decision.mode` is absent | `review decide` refuses, exit 2, a malformed policy naming `redelivery.mode`; nothing recorded. |
| `redelivery.mode` is `policy` and `decision.mode` is `operator` | The same refusal, naming `redelivery.mode`; nothing recorded. |
| `land open` for an attempt after a delivered one that no hold on a failed outer result preceded | Refused, exit 2, `not-held-after-delivery`; nothing pushed. |
| `review land` on a delivered candidate | Refused, exit 2, `delivered`. |
| A finding's summary begins `Spec-Drift-Waiver:` | It reaches the rework prompt as data and never the pull-request body. |
| `land open` for the reworked attempt | One commit on the delivered branch, parent the delivered head; the same pull request; body regenerated. |
| The same when the pull request was armed | Disarmed, then pushed; not re-armed. |
| Somebody pushed to the delivered branch | Refused, exit 2, `branch-moved`; nothing pushed. |
| The pull request was closed before the redelivery | Refused, exit 2, `pull-request-closed`. |
| A third rework on a run with three attempts | `run --rework` refuses `rework-bound`; the run stays held. |
| The owner approves the exception while the rework runs | `land record` answers `merged`; `land open` for the rework refuses `pull-request-closed`. |

## 4. Out of scope

- **Reading a failed check's log.** A check's failure is recorded by name
  and carries no finding. A log is large, untrusted and not written for a
  builder; a project that wants a check's failure reworked puts the check
  in its acceptance suite, where it fails before delivery.
- **Re-running a review or a job, and cancelling a superseded run.** Spec
  063 section 4 and `land cancel-superseded` stand.
- **Updating a pull request that is behind its base, restacking and
  retargeting.** `land restack` stays an operator's.
- **Answering review comments, resolving threads or commenting.**
- **A rework after the pull request merged or closed.** That is a new run.
- **Raising the attempt bound.** Spec 082's bound of 3 counts every
  attempt, so a run is delivered at most three times.
- **Approving the review-exception.** The owner's act, unchanged.

## 5. Resolved decisions

**2026-12-03: the outer gate's findings are carried, not re-judged.** The
hosted review already produced findings in spec 068's shape for exactly
this head. Asking a local judge to read the pull request again would spend
a session to restate them and could disagree with the review whose verdict
gates the merge.

**2026-12-03: a failed check alone is a person's.** A finding gives a
builder a path and a sentence. A check name gives it neither, and the
candidate already passed the project's own suite inside the confinement, so
a check that fails outside it shows a difference between the two that a
builder cannot see from a name.

**2026-12-03: the same branch and the same pull request.** A second pull
request would leave the first open with its findings, its waiting runs and
its review history, and nothing here may close it. A commit on top of the
delivered head keeps one conversation and needs no force, because the
reworked candidate is built on the same base and its commit names the
delivered head as its parent.

**2026-12-03: the default is a person.** A rework spends provider usage and
pushes to a remote on the word of a hosted model. A project opts into that
with a committed value, as it opts into a policy landing anything at all.

**2026-12-03: a waiting exception does not block the hold.** In a
repository that asks the owner on every review with findings, waiting for
the exception first would make every failed delivery a person's, which is
the state this spec exists to leave. The owner loses nothing: approving
merges, and the record then says `merged`.

**2026-12-04: the run's latest delivery is the one read.** `land record`
reads the pull request the latest `pull-request` record of the run names,
whichever attempt wrote it, and appends its end and its outer result under
that attempt. So it still answers while a rework attempt is undelivered.

**2026-12-04: a hold names the result it answers.** "No decision since the
result" is read as: the decision in force for the delivered attempt does not
carry that result's identity in its `delivery` member. No record positions
are compared. A recorded result is answered by `land record` without reading
the gate again.

**2026-12-04: a hosted finding is kept only if it reads.** One without a
workspace-relative path or a summary is dropped by spec 068's rule; the
result's word is the review's own outcome, so a `findings` review whose
findings all drop is `failed` with nothing to carry, which is a person's.

**2026-12-04: what a redelivery records.** The disarm is its own bracketed
effect, `disarm`. The body edit is the `pull-request` effect, whose `done`
record names the same number, the head, `redelivery` (the count of earlier
delivering attempts, the `<k>` of the body line) and `answers`, the result.
A pull request `land open` reads as merged or closed is refused and not
recorded; recording an end is `land record`'s.

**2026-12-04: what the invariance test masks.** Spec 068 derives a
finding's id from its summary, so the twins differ in that id as in the
summary. The suite masks the summary, those ids and the block's digest, and
requires every other byte of the outer result, the hold, the rework's
admission, its block and the attempt's intent to be equal.

**2026-12-06: the live record, read against section 3.2.** Verification
leaves one thing to a live run: that a real hosted review's record reads as
section 3.2 expects. The first unattended run (spec 091) wrote one
`delivery-result` for the pull request `land open` made. It holds what item
4 lists and nothing else: the delivery's identity, the delivered head (the
completion commit), the pull request, the review's outcome word, a null
check-run identity, no findings, no failed checks, no waiting exception,
and `unreviewed`. That is the table's third row applied to an `absent`
review, as written. What the run exposed was not in the record's shape: the
review was absent only because it had not started, which spec 104 now reads
as `pending` within a window. The hosted review later ended in `findings`,
but the branch had by then been corrected by hand, so `land record` would
read `head-moved` and no second result was appended. A `failed` or `passed`
result carrying a real check run's identity and real findings has therefore
not been written by a live run; the scripted tests remain its only
evidence.

## Verification

Each line is one command, and each names a test the implementing change
added. The tests use a local bare repository as `origin`
and the scripted `gh` spec 063's tests use; that a real hosted review's
record reads as section 3.2 expects is shown by one live run.

```verify:cli
cargo test -p statecraft-run --locked --test review_records delivery_result_
cargo test -p statecraft-review --locked --test policy redelivery_
cargo test -p statecraft-cli --locked --test land record_outer_
cargo test -p statecraft-cli --locked --test land redelivery_
cargo test -p statecraft-run --locked --test rework hosted_findings_invariance_
```
