---
id: "085-delivery-completes-the-spec"
title: "Delivery completes the spec: a candidate never changes a spec's lifecycle, and `land open` marks the spec complete only under a policy the owner committed"
status: approved
implementation: complete
created: "2026-12-03"
summary: >
  Amends spec 082. In this corpus the change that implements a spec also
  flips it to `implementation: complete`. A candidate that does so changes
  the lifecycle policy, which spec 005 section 3.3 reads as an authority
  change: it is never accepted on its own suite, and spec 082's policy never
  lands it. So nothing the unattended loop builds can be accepted while it
  marks its own spec done, and nothing else marks it. This spec moves the
  mark from the candidate to delivery. A session is told not to edit a
  spec's front matter. `land open` adds one more commit to the delivered
  branch, which sets the run's spec to `complete` and regenerates the
  derived shards, only when the acceptance is `accepted` on the spec's whole
  suite, the decision is `land`, and the project's committed declaration
  says deliveries complete their spec. Without that declaration nothing
  changes: the pull request is delivered with the flag untouched and says a
  person completes it.
amends:
  - "082-judges-and-decision"
extends:
  # `land open`'s completion commit and the bound on what it may change.
  - { spec: "063-land-verbs", unit: { kind: directory, path: "crates/statecraft-land/" }, nature: additive }
  # The `completion` member of the project block's `review`.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # The confined producer run that regenerates the derived shards.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The `completion` member of the delivery record.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The prompt's fixed paragraph, and the binding of `land open`.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # The one sentence of section 3.6.
  - { spec: "056-review-guide", unit: { kind: file, path: "REVIEW.md" }, nature: additive }
  # The review policy reader admits `completion` beside `checks`, `decision`
  # and `rework` (section 3.8), and acts on none of it.
  - { spec: "082-judges-and-decision", unit: { kind: directory, path: "crates/statecraft-review/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "056-review-guide"
  - "063-land-verbs"
  - "082-judges-and-decision"
obligations:
  - id: "I-1"
    kind: invariant
    text: "No candidate changes a spec's lifecycle and is accepted: spec 005 section 3.3 stands unchanged, and a candidate that edits a spec's status or implementation is an authority change under every completion policy."
    anchor: "3-1-what-a-candidate-may-change-in-a-spec"
  - id: "R-1"
    kind: requirement
    text: "The prompt of a run attempt tells the session not to edit the front matter or the verification commands of any spec; the sentence is advice and is evidence of nothing."
    anchor: "3-1-what-a-candidate-may-change-in-a-spec"
  - id: "R-2"
    kind: requirement
    text: "The completion policy is one member of the committed project block, read at the run's base revision, with the values owner and delivery; absent it is owner, and no other layer supplies it."
    anchor: "3-2-the-completion-policy"
  - id: "R-3"
    kind: requirement
    text: "land open completes the run's spec only when the policy at the base is delivery, the producer reports the spec approved and not yet complete at the base, and the acceptance in force ran every command of the spec's suite with none skipped and at least one run; in every other case it delivers without completing and records which condition was unmet."
    anchor: "3-3-when-delivery-completes-the-spec"
  - id: "R-4"
    kind: requirement
    text: "Completion is one more commit on the delivered branch, whose parent is the delivered commit and whose tree differs from it in exactly the implementation line of the run's spec and in paths under the derived directory the base declares; a result that differs anywhere else is discarded and the delivery is not completed."
    anchor: "3-4-the-completion-commit"
  - id: "R-5"
    kind: requirement
    text: "The producer that regenerates the derived shards is the one the base pins, and it runs inside the protected evidence boundary with the scratch tree and a temporary directory as its only writable roots."
    anchor: "3-4-the-completion-commit"
  - id: "R-6"
    kind: requirement
    text: "The delivery record and the pull-request body say whether the delivery completed the spec, and when it did not, why, in a word from a closed set."
    anchor: "3-5-what-the-record-and-the-pull-request-say"
  - id: "R-7"
    kind: requirement
    text: "The repository's review guide states that a completion made by land open under the committed policy is the owner's standing act, and that a move to complete in any other shape remains a finding."
    anchor: "3-6-the-review-guide"
  - id: "V-1"
    kind: verification
    text: "With no completion member land open delivers one commit and the body says owner; with delivery it adds one commit that changes only the implementation line and the derived shards; a spec already complete, a suite with a skipped block, a failed producer run and a producer that writes outside the derived directory each deliver without completing and name the reason; a candidate that flips its own spec is an authority change under both values; the prompt carries the paragraph."
    anchor: "verification"
    inputs:
      - "crates/statecraft-land/src/lib.rs"
      - "crates/statecraft-cli/src/attempt.rs"
---

# 085: Delivery completes the spec

## 1. Purpose

A spec in this corpus is `implementation: pending` until the change that
builds it lands, and that change flips the flag itself: pull requests #465,
#468 and #476 each set `implementation: complete` and added a dated section 5
entry beside the code.

A candidate built by a managed run cannot do that. Spec 005 section 3.3.2
reads spec-spine's `lifecycle` class as the **policy** member of the
authority set, so a candidate whose diff changes `implementation` is an
authority change: it is not accepted on its own suite, no receipt is minted,
`review land` refuses what acceptance did not accept, and spec 082 section
3.7's policy never lands a candidate that touches the authority set. The
first live run's session, on 2026-12-02, made exactly that edit.

If the session leaves the flag alone, the candidate can be accepted and
delivered, and the spec stays `pending` after the merge. The producer then
offers it as ready again, and a driver has to stop for a person after every
spec it builds.

Both rules are right. A candidate must not be able to say its own work is
done, and a spec that is done has to be marked. What is missing is somebody
other than the candidate who marks it. This spec gives that act to delivery,
under a policy the owner commits once.

## 2. Territory

- `crates/statecraft-land/` (spec 063's, extended): the completion commit.
- `crates/statecraft-environment/` (spec 002's, extended): the `completion`
  member.
- `crates/statecraft-home/` (spec 002's, extended): the confined producer
  run.
- `crates/statecraft-run/` (spec 003's, extended): the `completion` member
  of the delivery record.
- `crates/statecraft-cli/` (spec 006's, extended): the prompt and the
  binding.
- `REVIEW.md` (spec 056's, extended): one sentence.

## 3. Behavior

### 3.1 What a candidate may change in a spec

Spec 005 section 3.3 is unchanged. Under it, and under the spec-spine this
repository pins (0.32.0, measured on 2026-12-03 by running `delta` over one
commit per edit), an edit to a spec's own `spec.md` reads as follows:

| Edit | Class | For acceptance |
|---|---|---|
| Body prose in any numbered section, including a dated section 5 entry | `requirement` | No member. Acceptable. |
| `summary`, an obligation's `text`, a verification obligation's `inputs` | `requirement` | No member. Acceptable. |
| The regenerated shards under the derived directory | `derived` | No member. Acceptable. |
| `implementation` or `status` | `lifecycle` | The policy member: an authority change. |
| `establishes`, `extends`, `amends` or `depends_on`, an entry added or changed | `authority` | The policy member: an authority change. |
| A command in a `verify:cli` block | `verification` | The acceptance-instructions member: an authority change. |
| Prose of the `## Verification` section outside the fenced block, with no other edit to the file | `unknown` | No answer (spec 005 section 3.3.3): refused. |

A candidate therefore never changes a spec's lifecycle and is accepted. That
holds under every value of section 3.2: the completion policy changes what
delivery writes, and nothing about what a candidate may.

The prompt of a `run` attempt gains one fixed paragraph, shipped in the
binary:

```
Do not edit the front matter of any spec (the block between its first two
`---` lines) or the commands in a `verify:cli` block. You may edit a spec's
body, for example to record a decision the spec left open. Whether the spec
is marked complete is decided after your work is accepted. If the work
cannot be done without such an edit, say so in your final message.
```

The paragraph saves an attempt that would otherwise be refused at
acceptance. It bounds nothing: the bound is spec 005 section 3.3, which
reads the candidate's diff whatever the session was told.

### 3.2 The completion policy

The project block's `review` member (spec 082 sections 3.2 and 3.7) gains
one member:

```json
"project": { "review": { "completion": "delivery" } }
```

| Value | Meaning |
|---|---|
| `owner` | A person completes a spec. Delivery never changes a spec's lifecycle. This is also what an absent member means. |
| `delivery` | `land open` completes the run's spec when section 3.3 holds. |

Any other value refuses `land open`, exit 2, naming the member. Only the
committed project layer supplies it, as it alone supplies the rest of
`review`. It is read at the run's base revision and never from the
candidate, and the declaration it lives in is a member of the authority set,
so a candidate that sets it is an authority change and is not delivered by
this route.

### 3.3 When delivery completes the spec

`land open` already requires a decision in force of `land`, an acceptance in
force that reads `accepted`, and a candidate that has not moved (spec 082
section 3.9). After those checks and before its first effect it decides
completion once, and records the answer with the commit effect:

| Condition, in this order | Unmet reads |
|---|---|
| The policy at the base is `delivery`. | `not-configured` |
| The producer, asked at the base, reports the run's spec `approved` with `implementation` of `pending` or `in-progress`. | `spec-not-pending` |
| The acceptance in force ran at least one command of the spec's suite, and lists no command that did not run and no skipped block. | `suite-incomplete` |
| The completion commit of section 3.4 could be built. | `refresh-failed`, `out-of-bounds` |

When every condition holds, delivery **completes** the spec. Otherwise it
**does not complete**: the three effects of spec 082 section 3.9 happen as
they do today, the spec's flag is untouched, and the first unmet condition
is recorded. Not completing is never a refusal and never a failure of `land
open`: a pull request without the mark is what every delivery was before
this spec, and a person completes it.

The decision of `land` may be the policy's or an operator's. An accepted
candidate touches no authority-set path, because spec 005 section 3.3 does
not accept one that does, so no condition here restates that.

A spec built by several pull requests, as spec 082 section 3.14 plans for
itself, is not completed by the first of them through this route: its suite
names tests the later ones add, so no acceptance of the first is
`accepted`, and a person delivers it.

### 3.4 The completion commit

Completion is one more commit on the delivered branch. Spec 082 section
3.9's first effect is unchanged: the **delivered commit**, whose tree is the
accepted candidate's and whose parent is the run's base revision. The
completion commit's parent is the delivered commit. Both are built before
anything is pushed, and the one push carries both.

Its tree is built in four steps:

1. **Export.** The delivered commit's tree is exported to a scratch
   directory in the delivery's exchange area of the product home.
2. **The edit.** In `specs/<spec-id>/spec.md`, inside the front matter, the
   one line that begins `implementation:` is replaced by `implementation:
   complete`. A file with no such line in its front matter, or more than
   one, is `spec-not-pending`. Nothing else in the file is touched: no
   prose, no verification note, no decision entry.
3. **The refresh.** The producer's `compile` and `index` are run over the
   scratch tree. The executable is the one the base pins, resolved as spec
   005 section 3.3.1 rule 2 resolves the classifier and never from the
   candidate. It runs inside the protected evidence boundary of spec 004
   section 3.18, because the tree it parses holds content a session wrote:
   the scratch directory and a temporary directory are its only writable
   roots, and it has no network. A run that fails, exceeds 300 seconds or
   cannot be confined is `refresh-failed`. Afterwards the producer, asked in
   the same confinement, must report the spec `complete` and the scratch
   tree fresh; otherwise `refresh-failed`.
4. **The bound.** The scratch tree is read as data and compared with the
   delivered commit's tree. The only paths that may differ are the spec file
   of step 2, whose bytes must be exactly this product's edit, and paths
   under the derived directory the base's producer configuration declares.
   Any other difference is `out-of-bounds`, the scratch tree is discarded
   and the detail names the first such path.

The commit's author, committer and signature follow the delivered commit's
rule (the operator's identity, signed when `governance.require_signed_commits`
is set). Its message is `statecraft: <spec-id> implementation complete` and
a line break.

The completion commit is not part of the candidate and is not judged by the
acceptance in force: it changes no file a check of the suite reads as
source, and the pull request's required checks run on the head that carries
it. A gate that fails on that head is a failed pull request like any other.

`land open` resumed after a failure (spec 082 section 3.9) does not decide
completion again: the commit effect's recorded outcome names both commits,
or the reason there is one.

### 3.5 What the record and the pull request say

The `delivery` record (spec 082 section 3.10) gains two members:

| Member | Meaning |
|---|---|
| `head` | The commit the branch was pushed at: the completion commit when there is one, otherwise the delivered commit. A caller that names the delivered head, such as `land arm --head`, names this. |
| `completion` | `state`, `completed` or `not-completed`; when completed, the `commit`, the policy's digest and the paths changed; otherwise the `reason`, one word of section 3.3, and its detail. |

The pull request's body gains one line, after `Statecraft-Decision`:

```
Statecraft-Completion: delivery <policy digest> commit <completion commit>
Statecraft-Completion: owner <reason>
```

The first form is written when the spec was completed, the second when it
was not. Every value is a digest, an identity or a word from the closed set
`not-configured`, `spec-not-pending`, `suite-incomplete`, `refresh-failed`,
`out-of-bounds`, as spec 082 section 3.10 requires of every body line.

### 3.6 The review guide

`REVIEW.md` says, under "Spec-first changes", that a spec that moves to
`approved` or `complete` does so by the owner's act. The hosted review reads
that from the base and would report a completion commit as a candidate
claiming the owner's act. The implementing change appends this text to that
bullet, and changes nothing else in the file:

```
  One standing act is committed rather than made per change: where the
  base's `.statecraft/environment.json` sets `project.review.completion` to
  `delivery`, a pull request opened by `land open` moves the one spec its
  `Statecraft-Spec` line names to `complete`, in a commit of its own that
  changes that spec's `implementation` line and `.statecraft/derived/` and
  nothing else, and says so on a `Statecraft-Completion: delivery` line
  (spec 085). That is the owner's act and is not a finding. A move to
  `complete` in any other shape still is, and no committed value moves a
  spec to `approved`.
```

`REVIEW.md` is spec 056's file, extended here. It is a hashed input and not
a member of the authority set (spec 005 section 3.3.2), and the review reads
it from the base (spec 056 sections 3.1 and 3.2), so the sentence governs reviews
only after the change that carries it has merged.

### 3.7 What this narrows

Marking a spec complete has been the owner's act, made per change. This spec
lets the owner make it once per project instead, as a committed value: under
`delivery`, a spec is marked complete by a pull request no person wrote,
when the checks the spec itself declares passed on the candidate and a
`land` decision is on the record.

- **With no such value, nothing changes.** `owner` is the default and the
  meaning of an absent member. Delivery then never touches a lifecycle
  field, in any repository, and a person completes each spec as today.
- **Ratification is not narrowed.** No value moves a spec to `approved`.
  Section 3.3 requires the spec to be `approved` at the base already.
- **The mark is still not merged by this product.** The completion commit
  is part of a pull request. The required checks, the hosted review, the
  owner exception where one applies and the merge queue judge it as they
  judge any other, and the owner can close it.
- **The review cannot verify the claim.** The hosted review is given hunks
  and governance documents, and the project's declaration is not among
  them. A hand-written pull request that copies the body line reads to the
  review as a delivery would. That is the position of every claim the
  managed guide's rule 5 covers, and nothing in CI gates a move to
  `complete` today; a required check that recomputes the condition is a
  setup-profile change and is not in this spec.

### 3.8 The amended spec

- **Spec 082 section 3.7**: `review` carries `completion` beside `checks`,
  `decision` and `rework`.
- **Spec 082 section 3.9**: the delivered branch holds the delivered commit
  and, when section 3.3 holds, the completion commit; the one push carries
  both. Obligation `R-7`'s "delivers one commit whose tree is the accepted
  candidate's tree" stays true of the delivered commit and is no longer a
  count of the commits on the branch.
- **Spec 082 section 3.10**: the body gains `Statecraft-Completion`; the
  `delivery` record gains `head` and `completion`.

Spec 005 section 3.3 and spec 056 are not amended: the first is applied as
written, and the second owns a file whose text changes, not a requirement.

No acceptance command of spec 082 is replaced, so this spec declares no
`amends_verification`.

### 3.9 Observable negative cases

| Case | Required behavior |
|---|---|
| A candidate sets its spec to `implementation: complete`, under `completion: delivery` | An authority change; no acceptance on its own suite; nothing is delivered. |
| A candidate adds a dated section 5 entry and regenerated shards, and changes no front matter | Acceptable; no authority-set member is touched. |
| `land open` with no `completion` member at the base | One commit delivered; body `Statecraft-Completion: owner not-configured`; the spec's flag untouched. |
| `land open` under `delivery`, acceptance `accepted` on the whole suite | Two commits pushed; the second changes the `implementation` line and derived paths only; body names it. |
| `completion` set in the working tree and absent at the base | `not-configured`: the base is what is read. |
| `completion: "always"` | `land open` refuses, exit 2, naming the member; nothing pushed. |
| The spec is already `complete` at the base | Delivered, `owner spec-not-pending`. |
| The spec's suite has a skipped block, or the acceptance lists a command that did not run | Delivered, `owner suite-incomplete`. |
| The producer exits non-zero over the scratch tree, or the boundary cannot be established | Delivered, `owner refresh-failed`. |
| The producer run changes a path outside the derived directory | Delivered, `owner out-of-bounds`, the detail naming the path; the scratch tree is discarded. |
| `land open` fails at the push and is run again | The same two commits are pushed; completion is not decided again. |
| A candidate edits `project.review.completion` | An authority change; not accepted; not delivered. |

## 4. Out of scope

- **Moving a spec to `approved`.** Ratification stays the owner's act per
  spec.
- **Setting this repository's own policy.** The implementing change adds the
  member's reader and leaves this repository's declaration without it. The
  owner commits `delivery` here in a change of their own, or does not.
- **A candidate that needs a front-matter edit.** A spec whose
  implementation adds a crate has to add an `establishes` edge, which is an
  `authority` edit and an authority change. Such a candidate is not accepted
  and a person delivers it; nothing here changes that.
- **A CI check that a move to `complete` came from a delivery** (section
  3.7).
- **Editing the spec's prose at completion**: the `Pending implementation.`
  note of this corpus's convention, or a decision entry. The completion
  commit changes one line. A session may reword that note in a candidate
  that also edits the spec's body; alone, the edit is `unknown` (section
  3.1).
- **Completing a spec whose pull request was opened by hand.**
- **Reverting the mark** when a completed spec is later found wrong. It is
  amended as any spec is.

## 5. Resolved decisions

**2026-12-03: delivery marks the spec, not the candidate.** A candidate that
marks itself complete is judged by a lifecycle it wrote, which is the case
the authority-set rule exists for. Delivery runs after acceptance and after
a recorded decision, in the operator's process, from a tree this product
wrote: it is the first point at which something other than the candidate can
say the work passed.

**2026-12-03: a second commit, not a change to the delivered one.** The
delivered commit's tree is the accepted tree, and spec 082 compares the two
before pushing. Folding the mark into it would make every delivery differ
from what was accepted. A commit of its own keeps that comparison exact and
leaves the mark as one small diff a reader can check against the bound of
section 3.4.

**2026-12-03: a delivery that cannot complete still delivers.** The mark is
a claim, and a missing claim is always safe. Refusing the whole delivery
because the shards could not be regenerated would hold back accepted work
for a reason a person can settle in the pull request.

**2026-12-03: the producer runs confined.** `compile` and `index` parse
every spec and hash every source file in a tree a session wrote. Spec 004
section 3.18 rule 4 lets the unconfined product run the producer over the
operator's checkout or an export of the base, and this tree is neither.

**2026-12-03: one line is edited, and no prose.** The front matter's
`implementation` line is the lifecycle. Everything else in a spec is text a
person or a session wrote, and a product that rewrote it would be authoring
the corpus.

**2026-12-03: the default is `owner`.** A project opts in with a committed
value read at the base. A repository that never sets it sees no change in
any verb.

**2026-12-04: only `land open` reads the value.** The review policy reader
admits `completion` beside its other members and does not judge it, so
`run`, `accept` and `review` behave as before whatever it holds. `land open`
refuses a word it does not read with the existing `malformed-policy`, naming
the member, before its first effect.

**2026-12-04: the delivered commit's message has no completion line.** It is
written before section 3.4 can know the answer. The pull request's body and
the record carry it.

**2026-12-04: the base is asked through an export.** Condition 2 runs
`registry list --json` over an export of the base, which spec 004 section
3.18 rule 4 lets the unconfined product do. A producer that gives no answer
leaves the condition unmet, as `spec-not-pending`.

**2026-12-04: what condition 3 reads.** An acceptance that reads `accepted`
already ran at least one command and every command of the plan (spec 005's
receipt). What it cannot show is a skipped block, so the plan is read again
at the base, as acceptance read it; a plan that cannot be read is
`suite-incomplete`.

**2026-12-04: the tree is read as a candidate is.** Before and after the
refresh, the scratch tree is read as spec 081 reads a workspace: every path
of the delivered commit, and any other path only where the base's committed
ignore rules do not ignore it. A file the producer writes and the base
ignores, such as a build record, is not committed, and a gitlink is not
read. The scratch tree lies in the attempt's exchange directory. A
completion commit that cannot be written or signed is `refresh-failed`.

**2026-12-04: where `head` and `completion` are recorded.** Both are facts
of the commit effect's `done` record, which is where a resumed delivery
reads them; the push and pull-request records repeat `head`. `loop run`
reads the push record's `head`, and its `commit` for a delivery recorded
before this spec.

## Verification

Each line is one command, and each names a test the implementing change
added.

```verify:cli
cargo test -p statecraft-environment --locked --test review_completion
cargo test -p statecraft-cli --locked --test land open_completion_
cargo test -p statecraft-cli --locked --test contract_binding lifecycle_edit_
cargo test -p statecraft-cli --locked --lib attempt::tests::the_run_prompt_
```
