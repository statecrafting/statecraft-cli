---
id: "131-spec-return"
title: "A person who declines to ratify a draft returns it with findings bound to the draft's bytes, and an agent revision is dispatched against them"
status: approved
implementation: in-progress
created: "2026-12-05"
summary: >
  Amends specs 003, 005, 006 and 080. Today a reviewer who will not ratify a
  draft spec has no act to record: the refusal lives in a chat or a pull
  request comment, binds to nothing, and no agent can be sent to address it.
  This spec adds `spec return`, which records an operator's findings against
  the exact spec.md bytes the operator read, by their file-bytes-sha256
  digest, refusing stale when the draft has moved; shows a returned draft in `work list` and `work show`; and lets
  `run --revise <return-id>` dispatch one agent attempt whose prompt carries
  the findings in spec 082's rework block, whose candidate may change only
  that spec.md, and whose acceptance is a spec-spine 165 edit plan guarded by
  the digest the return recorded.
amends:
  - "003-work-and-run-semantics"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "080-work-order-and-questions"
extends:
  # The return record and its fold, the finding grammar, the admission of a
  # revise work order, the prompt block, the `revise` member of the work
  # order and of the intent, and the pure judgments of a revision's
  # acceptance.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # `spec return`, the `return` member of `work list` and `work show` and
  # the `returned` group; `run --revise`, and the revision checks `accept`
  # runs in place of the declared suite.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # The `ReviseNotAccepted` reason of an acceptance that mints no receipt.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-acceptance/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "024-review-budget-and-ratification"
  - "027-observation-and-proposals"
  - "068-finding-severity"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
obligations:
  - id: "R-1"
    kind: requirement
    text: "spec return records a return only when the spec's spec.md at the checkout's HEAD is committed, reads status draft, and the SHA-256 of its bytes (construction file-bytes-sha256) equals --expect-digest; a mismatch refuses with exit 2, error kind stale, reason stale-draft, naming the expected and the current digest, and appends nothing."
    anchor: "3-2-the-bytes-the-operator-read"
  - id: "R-2"
    kind: requirement
    text: "A return carries at least one and at most 50 findings, each with a severity of low, medium or high, an anchor that resolves in the draft at the returned commit (a heading anchor, a declared obligation id, or spec), a summary of at most 500 bytes, and an id built by spec 068 section 3.2's construction; a finding that fails any of these refuses the whole return."
    anchor: "3-3-findings"
  - id: "R-3"
    kind: requirement
    text: "The return record names the spec id, the commit read, the file-bytes-sha256 digest and git blob oid of its spec.md, the spec-155 item digest of the spec's full projection at that commit, the operator and reason, every finding, and the return it replaces if any; it is appended once, with no-replace, under the repository lock, to a hash-linked record in the product home, and never rewritten."
    anchor: "3-4-the-return-record"
  - id: "R-4"
    kind: requirement
    text: "work list and work show name, for each draft with a return in force, the return's id and record hash, its finding count, and exactly one state: awaiting-revision when the file-bytes-sha256 digest of HEAD's spec.md is the returned digest, or revised when it differs, with revisedBy naming the revise attempt that produced HEAD's spec.md or outside; a return never moves a draft into the eligible set."
    anchor: "3-6-where-a-returned-draft-shows"
  - id: "R-5"
    kind: requirement
    text: "run --revise <return-id> records detail.workOrder.revise naming the return id and record hash, is admitted for a draft only while that return is in force and the digest of HEAD's spec.md is the returned digest, starts from the return's commit, and appends the return's findings to the prompt as the delimited block spec 082 section 3.8 defines, labelled as findings returned by a person who declined to ratify."
    anchor: "3-7-dispatching-a-revision"
  - id: "R-6"
    kind: requirement
    text: "A revise attempt is accepted only when its candidate changes no path but the subject's spec.md and the derived shards a refresh writes, and spec-spine edit-plan, requested with the return's item digest as expected and the subject as ownSpec, answers a plan with no refusal whose post-image equals the candidate's spec.md bytes; a plan refusal is not-accepted naming the plan's refusal word, and a plan whose post-image differs from the candidate's spec.md is not-accepted revise-plan-mismatch."
    anchor: "3-8-acceptance-of-a-revision"
  - id: "I-1"
    kind: invariant
    text: "A return ratifies nothing, approves nothing and writes nothing in the repository; no verb of this spec changes a spec's status, and an agent attempt dispatched by it cannot set status approved because its acceptance refuses any status change."
    anchor: "3-9-what-a-return-is-not"
  - id: "V-1"
    kind: verification
    text: "Against a fixture repository and home: a return with a matching --expect-digest records and work list shows awaiting-revision; a return after the draft moved refuses stale-draft and appends nothing; an unknown anchor refuses the whole return; run --revise starts at the return's commit with the findings block in the prompt; a candidate that touches another path, changes status, or whose edit plan refuses stale-target is not-accepted naming the word; an accepted revision moves work list to revised."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/work_order.rs"
      - "crates/statecraft-run/src/rework.rs"
      - "crates/statecraft-cli/src/accept.rs"
      - "crates/statecraft-cli/src/commands.rs"
---

# 131: Request changes: a draft spec returned with findings

## 1. Purpose

The canvas's Specs screen has a row "Request changes, spec return", marked
missing: no spec and no code. It covers the other answer to a draft. A
person reviewing a draft either ratifies it (the owner's act, delegated for
the build-out on 2026-12-03; cli draft 130 specifies the ratify verb,
`spec ratify`) or declines. Today a
decline has no record. It sits in a chat or a pull request comment, it is
bound to no particular text of the draft, and nothing can send an agent to
address it, so the same findings are restated by hand on every revision.

This spec makes a decline a recorded act with three properties:

1. **Bound to what was read.** The findings name, by digest, the spec.md
   bytes the person read. A draft that moved while they read it is refused, not
   silently annotated (section 3.2).
2. **Structured like a review's findings.** Severity, anchor, summary and
   id, in the shape spec 082 section 3.4 gives a judge's findings and spec
   068 gives their ids, so an agent receives them exactly as it receives a
   rework's (section 3.7).
3. **Answered by an agent under existing machinery.** The revision is a
   spec 080 work order, its prompt is spec 082's rework block, and its
   acceptance is spec-spine's spec 165 edit plan, the "agent revision
   proposal bound to a draft digest" that spec-spine already ships in the
   pinned 0.32.0 (`spec-spine edit-plan`, measured 2026-12-05). Nothing here
   invents a plan format, a patch language or a second guard.

AGENTS.md lets an agent draft and amend a draft and never lets it ratify;
this spec keeps both halves (section 3.9).

## 2. Territory

No file is claimed, and no `extends` edge is declared: as spec 102 section
2 records, a draft that carries them would make the gate refuse every
change to those crates until ratification. The units the implementation
pull request will name:

- `crates/statecraft-cli/` (spec 006): the `spec return` verb, the `--revise`
  flag of `run`, the `work list` and `work show` members.
- `crates/statecraft-run/` (spec 003): the return record, its fold, and the
  admission of a revise work order (spec 080's member lives here too).
- `crates/statecraft-home/` (spec 002): the record's place in the product
  home whose shape spec 002 section 3.11 declares.
- The acceptance of a revise attempt (spec 005), invoking the pinned
  `spec-spine edit-plan` and `content select`.

## 3. Behavior

### 3.1 The verb

```
spec return <path> <spec-id> <operator> <reason...> --expect-digest <sha256> --finding <finding>...
```

The shape follows the existing operator verbs, noun then verb, then the
repository path, the subject, the operator and the reason (`override grant
<path> <spec-id> <operator> <reason...>`, spec 006; `review hold <path>
<run-id> <operator> <reason...> [--finding <id>]...`, spec 082 section 3.1).
The `spec` noun is new in this product's surface; cli draft 130's ratify
verb, `spec ratify`, is under the same noun (section 5).

The operator is a name recorded as supplied and not authenticated, as every
operator name of spec 002 section 3.35 is. Returning is not restricted to
the owner: any reviewer may decline, while only the owner ratifies.

`--expect-digest` is required. It follows the expected-state operands of
cli draft 126 (`--expect-attempt`, `--expect-decision`, `--expect-halt`; a
mismatch exits 2 with error kind `stale` and a `stale-*` reason), and cli
draft 130 guards its draft with the same operand and the same refusal,
`stale-draft`. One difference: there the operand is optional, here a return without it would
bind findings to whatever happened to be at HEAD, which is the defect this
spec exists to remove.

### 3.2 The bytes the operator read

Under the repository lock of spec 003, before anything is appended, the
verb reads `specs/<spec-id>/spec.md` at the checkout's HEAD and refuses,
exit 2, at the first that fails:

| Condition | Refusal |
|---|---|
| The spec id is not in `registry list --json` at HEAD | `unknown-spec` |
| The file differs from HEAD in the working tree or index | `uncommitted-draft` |
| Its `status` is not `draft` | `not-draft`, naming the status |
| The SHA-256 of its bytes differs from `--expect-digest` | error kind `stale`, reason `stale-draft`, naming both digests |
| The spec-155 item digest of the spec's `full` projection cannot be read with `content select --revision <HEAD>` | `digest-unavailable`, naming spec-spine's refusal |

The draft's **digest** is the SHA-256 of the spec.md bytes at HEAD,
construction `file-bytes-sha256`. It is the identity platform draft 011 B-1
takes as a `ratify` item's subject (cli draft 129 section 3.3 publishes it),
and the one platform draft 009 B-2's `spec.ratify` act binds as
`subject.digest` and draft 012's `statecraft/ratification/v1` binds as its
effect; none of them binds a git blob. The item digest is what spec-spine
165 section 3.9 takes as an edit plan's `expected`. The return records
both, because the inbox and the act speak in file digests and the planner
speaks in item digests. It also records the git blob oid of the same bytes,
for a reader that looks the text up with git; nothing compares on it.

A reader obtains the digest it shows from `work show --json` (section 3.6),
or as the SHA-256 of `git show HEAD:specs/<spec-id>/spec.md`.

### 3.3 Findings

`--finding` is repeatable and takes one string, `<severity>:<anchor>:<summary>`:

- **severity**: `low`, `medium` or `high`, spec 082 section 3.4's words.
  Unlike a judge's verdict, a missing or unknown word is refused, not read
  as `high`: a person can correct their own input.
- **anchor**: one of a heading anchor of the draft at the returned commit,
  in the form the corpus's obligation anchors use
  (`3-2-the-bytes-the-operator-read`);
  an obligation id the draft declares (`R-2`); or `spec` for the whole
  draft. An anchor that resolves to nothing is refused
  `finding-anchor-unknown`.
- **summary**: at most 500 bytes of UTF-8, one line.

The finding's id is spec 068 section 3.2's construction over path
`specs/<spec-id>/spec.md`, line null, and the summary prefixed with the
anchor and one space, so the same finding on the same anchor has the same
id across returns and a revision can be checked against it.

At least one finding is required (`no-findings`) and at most 50 are
accepted (`too-many-findings`); unlike a judge's list, nothing is cut. Any
refused finding refuses the whole return and appends nothing.

### 3.4 The return record

The records are one append-only, hash-linked file per repository in the
product home (spec 002 section 3.11), filed under spec 003's repository key
in `<home>/records/`, beside the run record and override journal of spec 003
and the request directories of specs 048 and 050:

```
<home>/records/<key>.spec-returns.jsonl
```

Each entry is written once, with no-replace on the entry, and holds:

| Member | Value |
|---|---|
| `id` | `return-NNNNNN`, the next free number in the repository |
| `spec` | the spec id |
| `commit`, `digest`, `blob`, `itemDigest` | section 3.2's identities; `digest` is `{ construction: "file-bytes-sha256", value }` |
| `operator`, `reason` | as given |
| `findings` | each finding's `id`, `severity`, `anchor`, `summary` |
| `replaces` | the return in force for the same spec it replaces, or null |
| `previous` | the record hash of the previous entry in the file, or null |
| `recordHash` | sha256 over the entry's canonical bytes without this member |

The answer, `--json` or text, names the id, the record hash, the digest
and the finding ids.

### 3.5 The return in force

The **return in force** for a spec is its latest return entry, until one of
these ends it:

1. a ratification of the spec (parallel draft 130's record, or a commit on
   the repository's default branch whose spec.md reads `approved`);
2. the spec leaving the corpus;
3. a later return for the same spec, which names it in `replaces`.

A revision does not end it. A return is answered when the operator who
reviews the revised text ratifies it or returns it again, never by the
agent's own attempt.

### 3.6 Where a returned draft shows

`work list` (spec 003) lists a ready draft under `excluded` with the
lifecycle policy's reason (section 3.1.1 there), and lists nothing about
drafts that are not ready. Both forms gain, for a draft with a return in
force, a `return` member:

| Member | Value |
|---|---|
| `id`, `recordHash` | the return in force |
| `findings` | the count, and the count at each severity |
| `state` | `awaiting-revision` while the digest of HEAD's spec.md is the returned `digest`; `revised` when it is not |
| `revisedBy` | for `revised`, the run and attempt whose accepted candidate produced HEAD's spec.md, or `outside` when no revise attempt did |

A draft that is not ready is listed in a third group, `returned`, so a
return is never invisible because its draft has unresolved dependencies.
`work show <spec-id>` prints the return in force in full, with the digest
of HEAD's spec.md, which is the value a reader passes as `--expect-digest`.

A return never moves a draft into `eligible`: the lifecycle policy reads
`status`, and a return changes no status.

**The desk.** cli draft 122 section 3.8 lists Needs-you sources and has none
for drafts. This spec proposes a sixth, "Returned drafts": each draft whose
return is in force and `awaiting-revision`, resolved by `run <path>
<spec-id> --revise <return-id>`. Its pipeline count `draft` (section 3.6
there) is unchanged; a returned draft is still a draft. Draft 122 is not
edited from here (section 3.10, M-3).

**The inbox.** Platform draft 011's `ratify` item is keyed on the spec id and
its subject is the spec.md file at a commit by its `file-bytes-sha256`
digest (its B-1; cli draft 129 section 3.3). A return is not a
ratification, so it does not resolve the item `resolved-elsewhere`. It
makes the need go away for that digest: the publisher (cli draft 129)
withdraws the open `ratify` item as `withdrawn` (draft 011 B-4), naming the
return's id and record hash, and opens no `ratify` item for a digest whose
return is in force. A revision changes the bytes, and draft 011 B-2 then
opens a new `ratify` item for the new digest. Neither draft 011 B-4's
`withdrawn` row nor cli draft 129's table yet lists a return among the
causes (section 3.10, M-4).

### 3.7 Dispatching a revision

```
run <path> <spec-id> --revise <return-id> [the work order flags of spec 080]
```

A revision is an attempt like any other: it records a spec 080 section 3.1
work order, with one new member, `revise`: `{ return, recordHash }`. It is
admitted only when, under the lock:

| Condition | Refusal |
|---|---|
| The return id names an entry in the repository's return record | `unknown-return`, naming the id given |
| That entry is for `<spec-id>` | `return-spec-mismatch`, naming the entry's spec |
| That entry is the return in force for `<spec-id>` (section 3.5) | `return-not-in-force`, naming the return in force for the spec, or `none` when no return is in force (ratified, left the corpus) |
| The digest of HEAD's spec.md is the returned `digest` | error kind `stale`, reason `stale-draft` |
| The spec is still `draft` | `not-draft` |

Spec 003 section 3.1.1's lifecycle policy refuses to schedule a draft for
building. A revise attempt does not build it: section 3.8 confines its
candidate to the spec's own text. So the policy's refusal does not apply to
a work order carrying `revise`, and nothing else is admitted by that
member; this is the amendment to spec 003, and it needs no override of
spec 003 section 3.1.1 point 2.

The attempt starts from the return's `commit`, as a rework starts from the
run's recorded base (spec 082 section 3.8), so the candidate is one change
against the text that was returned. Its prompt is the revision prompt (a
fixed text in the CLI naming the spec's path and the rule of section 3.8)
followed by the findings as the delimited block spec 082 section 3.8
defines: for each finding its id, severity, anchor in place of path and
line, and summary, then the operator's reason. The block is labelled as
findings returned by a person who declined to ratify. The intent records
`detail.revise`: the return id, the finding ids and the block's digest.

The block is untrusted text exactly as a judge's is: the session runs under
the work order and confinement every attempt runs under, and that, not the
label, bounds what the text can cause.

A revise attempt is never started by a return. It is this verb, invoked by
an operator or by a driver, as spec 082 section 3.8 says of rework.

### 3.8 Acceptance of a revision

A revise attempt's acceptance (spec 005) replaces the declared suite with
these checks, in order, recording the first that fails as `not-accepted`
with its word:

1. The candidate's changed paths are the subject's spec.md and, at most,
   the derived shards the repository's refresh writes. Anything else is
   `revise-out-of-scope`, naming the paths.
2. The candidate's spec.md still reads `status: draft`, and its `id` is
   unchanged. Otherwise `revise-status-changed`.
3. The CLI writes a spec-spine 165 request with `scope.ownSpec` the subject
   and one `replace-unit` operation whose target is the subject's spec.md
   as a `file` selector, whose `expected` is the return's `itemDigest`, and
   whose content is the candidate's spec.md bytes, and runs `spec-spine
   edit-plan --request <file> --repository <key> --revision <return commit>
   --json`. A refusal is `not-accepted` with the plan's refusal word
   (`stale-target`, `approved-spec-text`, `unauthorized-target` and the rest
   of spec 165 section 3.14's closed set). A plan whose authority effect is
   anything but a draft's own text is `revise-authority`, naming the effect.
4. The plan's post-image of spec.md equals the candidate's bytes; otherwise
   `revise-plan-mismatch`.
5. The repository's declared delivery check runs on the candidate, as spec
   107 makes `accept` do, so a revision that leaves the corpus not compiling
   or the gate red is not accepted.

The receipt records the plan's digest beside the usual members. Judges,
the decision and delivery then apply unchanged (spec 082): a revision is
delivered as a pull request like any candidate, and the reviewer reads it
there.

Spec 165 section 3.16 says nothing in spec-spine applies a plan. Here the
plan is not applied either: the candidate is already the agent's committed
bytes, and the plan is the independent check that those bytes are a
governed edit of the returned text and nothing more.

Whether spec-spine 0.32.0 resolves a `file` selector on a spec.md for
`replace-unit` is not measured. If it refuses `unsupported-target-kind`, the
implementation uses one `replace-unit` per changed `spec-section`, and a
frontmatter change, which no spec 165 operation covers beyond `add-claim`
and `add-trace-relation`, is refused `revise-unplannable` and reported to
spec-spine as a finding (spec 003 section 3.1: a missing upstream fact is
named, not reconstructed).

### 3.9 What a return is not

A return ratifies nothing, approves nothing and writes nothing in the
repository. It is not a spec 082 decision: it has no candidate and lands
nothing. It is not the platform's request-changes (platform spec 005),
which is on a revision of code; mapping one onto the other is the known
contradiction 3 and this spec does not resolve it. It is not a spec 024
review exception, and does not affect one. No verb here changes a spec's
`status`, and a revise attempt cannot, by section 3.8 check 2.

### 3.10 Surfaces

Exist today, read in source or spec:

- `work list`, `work show` (spec 003 sections 3.1, 3.1.1; spec 006).
- `run <path> <spec-id>` and its work order (spec 080 section 3.1).
- The rework findings block and finding shape (spec 082 sections 3.4, 3.8);
  finding ids (spec 068 section 3.2).
- `proposal show` and the closed subscription table (spec 027 sections
  3.4, 3.9). A return is not an observation of a commit, so it raises no
  proposal (section 5).
- `spec-spine edit-plan` and `content select` in the pinned 0.32.0
  (spec-spine specs 165 and 155).

Missing, each with the spec that should own it:

| | Surface | Owner |
|---|---|---|
| M-1 | `spec return`, the return record, `run --revise`, the revise acceptance | this spec |
| M-2 | The ratify verb and record that ends a return in force (section 3.5 rule 1) | cli parallel draft 130 |
| M-3 | A "Returned drafts" Needs-you source on the desk | cli draft 122 section 3.8 |
| M-4 | `withdrawn` caused by a return, and no `ratify` item for a digest with a return in force | platform draft 011 B-4, and cli draft 129 (the inbox publisher) |
| M-5 | A return recorded at the cell | none: a return stays local (section 5, 2026-12-08) |

## 4. Out of scope

- Ratification itself (parallel draft 130) and the review exception (spec
  024).
- Returning an approved spec. A change to an approved spec is an amendment,
  a new draft (spec 165 section 3.6).
- Comments without a decline, threaded discussion, or resolving findings
  one by one.
- Publishing returns to the hub; the publisher reads `work list --json`.
- Proposing a revision automatically on a return.
- Delivering a revision onto a draft's own unmerged branch (section 5,
  2026-12-07).

## 5. Resolved decisions

**2026-12-05: `spec return`, noun then verb.** No `spec` noun exists in
spec 006's table; every operator act has the shape noun, verb, path,
subject, operator, reason. Cli draft 130's ratify verb shares the noun as
`spec ratify`.

**2026-12-05: bound to the blob and the item digest.** Superseded on
2026-12-06 (below): the identity the platform drafts bind is the file
digest, not the blob. The rest stands: the item digest is what spec-spine
165 guards, and recording one identity and recomputing the other later
would let the two disagree.

**2026-12-05: the draft guard is required** (named `--expect-blob` until
2026-12-06, now `--expect-digest`). Optional operands (cli draft 126)
protect a caller that chooses protection; findings are worthless against
text the reviewer did not read.

**2026-12-05: findings are human-authored and refused, never coerced.**
Spec 082 reads a bad severity as `high` because a model wrote it; a person
at the prompt can fix the word.

**2026-12-05: the record is local, in the product home.** Spec 082's
decisions are local; a return is the same kind of operator act. The
repository holds nothing until a revision lands.

**2026-12-05: a revision is a run, not a new dispatcher.** The work order,
the rework block, acceptance, judges and delivery already exist; the only
additions are the `revise` member, the lifecycle carve-out confined by
section 3.8, and an acceptance that asks spec-spine 165.

**2026-12-05: no spec 027 proposal.** Spec 027's subscriptions are closed
and observe commits; a return is not a commit. Adding a subscription would
amend that closed table for a dispatch an operator makes in one command.

**2026-12-05: a return withdraws a `ratify` item, it does not resolve it.**
Resolution in draft 011 means the need was met; a return means the need
moved to a revision, and a new digest raises a new item.

**2026-12-06: bound to the file digest; the guard is `--expect-digest`.**
Platform draft 009 B-2's `spec.ratify` binds `subject.digest` with
construction `file-bytes-sha256`, draft 011 B-1 and cli draft 129 key the
`ratify` item's subject on the same digest, and draft 012's effect binds
it; none binds a git blob, so the 2026-12-05 reason for the blob was wrong.
The return now binds, compares and shows the file digest, and keeps the
blob only as a recorded lookup aid. The guard is renamed `--expect-digest
<sha256>`, refusing error kind `stale`, reason `stale-draft`: cli draft
126's `--expect-*` and `stale-*` convention, and the same operand and
refusal cli draft 130 uses for its draft guard, so the two verbs over one
draft speak alike. A heading named after the blob was renamed with it, and
R-1's anchor follows.

**2026-12-06: a return is not a decision of `spec.ratify`.** Platform draft
009 B-2 gives `spec.ratify` draft 012 B-6's `to` vocabulary, `approved`,
`superseded` or `retired`, each a lifecycle transition; the earlier text
here said its decision was `ratify` and proposed `return` as a second one,
which would break the effect's vocabulary. Whether a return is also
recorded at the cell is now open item 2, stated with both options and no
recommendation: it turns on what the phone may author, which is part of
the canvas-versus-seat direction the owner deferred (2026-12-05). Nothing
in this spec depends on the answer; the local record of section 3.4 is the
same under both.

**2026-12-07: any named operator may return a draft.** The owner took the
recommendation: a return is open to any named operator, as `review hold`
is, and ratification stays the owner's. Limiting it to the owner would
leave a delegated reviewer no recorded way to decline.

**2026-12-07: a revision is delivered as its own pull request.** The owner
took the recommendation: the revision is based on the return's commit and
the reviewer merges it into the draft's branch. Pushing to a person's draft
branch is a separate grant this spec does not make.

**2026-12-07: a return is not committed into the draft.** The owner took
the recommendation: the revision's own decision entry cites the return id,
so the repository holds no entry no agent was asked to write.

**2026-12-08: a return stays local.** The owner chose option (a): a return
is recorded only in the product home, as section 3.4 defines, and the
platform gains no record kind for it. It follows the owner's 2026-12-07
direction that the phone decides and does not author. M-5 therefore asks
nothing of the platform.

**2026-12-08: what the run crate reads and refuses.** A return is in force
while the spec.md at the checkout's HEAD exists and does not read
`approved`; the ratify record of draft 130 is not read until it exists
(section 3.5 rule 1). Beside the three words section 3.3 names, a finding
that is not three colon-separated parts refuses `finding-malformed`, an
unknown severity `finding-severity-unknown`, and a summary that is empty,
over the bound or carries a control character `finding-summary-invalid`.
`status` and `id` are read from the front matter's top-level lines, and a
text that states either twice has neither, so it is no draft. The
operator's name is inside the findings block beside the reason: the prompt
carries nothing a person typed outside the markers. A revise attempt's
intent records its admission as `revise`, naming the return.

**2026-12-08: how `spec return` asks spec-spine, and what the lists carry.**
`content select` is given its request on standard input, named
`/dev/stdin`, so nothing is written to a temporary directory. The spec id
is looked up in `registry list` before git is asked for any path formed
from it. A row of `work list`'s `returned` group carries the `status` HEAD's
spec.md reads beside the `return` member. `work show` carries the return in
force as `return`: section 3.6's members, `headDigest`, and the entry as
`record`.

**2026-12-08: what was measured of the plan.** Against the pinned 0.32.0:
`content select` answers a different item digest for a `spec` selector and
for a `file` selector over the same spec.md, and `edit-plan` guards a
`replace-unit` whose target is a `file` selector with the file item's
digest, refusing `stale-target` when handed the spec's. Spec 135 therefore
has the return record the file item's digest and the plan guarded by the
recorded value. A `file` selector on a spec.md resolves for `replace-unit`
(the plan came back `ready` with exact post-image bytes), so the
`spec-section` fallback of section 3.8 is not taken. A plan whose
`authorityEffect` is `none` is a draft's own text. `status` and `id` are
not in a plan's vocabulary (a post-image that reads `approved` is planned
`ready` with effect `none`), so check 2 reads them from the candidate and
is the only check that holds I-1 for a revision.

**2026-12-08: how a revision is judged and what its receipt records.**
`edit-plan` is given its request on standard input, as `content select`
is. A plan that refuses is enveloped (`report`), a ready one is the bare
plan; both are read. Check 1 lists the candidate's changed paths with
rename detection off, so a file moved under the derived directory is named
where it was, and a listing that cannot be read is out of scope. A
candidate spec.md that is not UTF-8 is `revise-plan-mismatch`: the plan is
asked about text and check 4 compares bytes. An acceptance that cannot read
the returned text names `digest-unavailable`, one that cannot ask
spec-spine `plan-unavailable`, and one whose return the record no longer
holds `unknown-return`. A revision has no declared suite, so its
receipt's `suite` lists the three checks that ran (`revise-scope`,
`revise-status`, and `spec-spine edit-plan <plan digest>`), which is where
the receipt records the plan's digest; check 5 is spec 107's delivery
check, run after them as for any attempt. Because check 1 confined the
candidate to the subject's text, the authority-set evaluation is not run
for a revision: the plan's authority effect is its verdict.

**2026-12-09: a revision's run under spec 135.** The run is
`<spec-id>.<return-id>`, and the spec it is for is read by taking the
return id its intent records off the run's name, never from the name alone.
The attempt's record keeps `specId` as the spec; the run is its `runId`.
Its delivered pull request is titled as a revision of the returned draft.
`loop run` does not list a revision's run among delivered specs: the
reviewer who returned the draft merges it (2026-12-07, above).

**2026-12-09: a candidate that changes nothing, and a plan that states less
than it should.** Section 3.8 does not say what a candidate identical to
the returned text is. Measured against the pinned 0.32.0, a `replace-unit`
whose content is the returned text is planned `ready`, effect `none`, with
a post-image equal to it, so checks 2 to 4 would pass it. Check 1 is
therefore read as written: the changed paths are the subject's spec.md and,
at most, the shards, so a candidate whose changed paths do not include the
spec.md (none at all, or the shards alone) is `revise-out-of-scope`, naming
the spec.md it does not change. No word is added. A ready plan that states
no post-image of the spec.md is `revise-plan-mismatch`, since check 4 has
nothing to compare, and one that states no `planDigest` is
`plan-unreadable`, since the receipt would record no plan. Acceptance no
longer reads the returned text itself (the plan's guard and check 1 cover
it), so `digest-unavailable` is not named at a revision's acceptance; the
2026-12-08 entry above said it was.

## Verification

Each line is one command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-run --locked --test spec_return
cargo test -p statecraft-cli --locked --test spec_return
cargo test -p statecraft-cli --locked --test run_revise
```
