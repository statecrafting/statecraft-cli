---
id: "135-return-file-digest-and-revision-run"
title: "A return records the file item digest its revision's plan is guarded by, a revision that fails a check is recorded failed with its word, and a revision is its own run"
status: approved
implementation: in-progress
created: "2026-12-09"
summary: >
  Amends spec 131. Three corrections the owner decided on 2026-12-09, each
  from a measurement. Spec 131 has a revision's edit plan guarded by the
  return's item digest, and the pinned spec-spine guards a file target with
  the file item's digest, which the return did not record: the return now
  records it, and acceptance reads the record and recomputes nothing. Spec
  131 says a revision that fails a check is recorded not-accepted, and spec
  005's acceptance words have no such word: it is recorded failed, and the
  check's closed word is its reason. And a revise attempt was an attempt of
  the run named after the spec, where spec 093 then refused every later
  build of that spec: a revision is now its own run, named after the spec
  and the return.
amends:
  - "131-spec-return"
extends:
  # The return record's `fileItemDigest` member, and the run a revision
  # belongs to.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: corrective }
  # `spec return` reads and records the member; `run --revise` and the verbs
  # that take a run id name the revision's run.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
depends_on:
  - "003-work-and-run-semantics"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "080-work-order-and-questions"
  - "093-workspace-follows-base"
  - "131-spec-return"
obligations:
  - id: "R-1"
    kind: requirement
    text: "spec return reads, under the same lock and before anything is appended, the spec-155 item digest content select answers for the file selector of the spec's spec.md at HEAD, refuses digest-unavailable when it cannot be read, and records it in the entry as fileItemDigest beside itemDigest; an entry without the member does not read, and the record is then not intact."
    anchor: "3-1-the-return-records-the-file-item-digest"
  - id: "R-2"
    kind: requirement
    text: "A revise attempt's edit plan is requested with the return's recorded fileItemDigest as expected; acceptance asks content select for no digest and computes none from the return's commit. This replaces the words the return's item digest in spec 131's R-6 and in its section 3.8 check 3."
    anchor: "3-2-what-the-plan-is-guarded-by"
  - id: "R-3"
    kind: requirement
    text: "A revise attempt that fails a check of spec 131 section 3.8 is recorded with the acceptance word failed and, as its reason, the closed word of the check that failed or the plan's refusal word; no acceptance word is added to spec 005's. Wherever spec 131 says such an attempt is not-accepted, it is this record."
    anchor: "3-3-the-word-of-a-revision-that-fails-a-check"
  - id: "R-4"
    kind: requirement
    text: "A revise attempt is an attempt of the run <spec-id>.<return-id> and never of the run <spec-id>: run --revise names that run in its answer, a repeated run --revise for the same return is that run's next attempt, every verb that takes a run id takes it, and revisedBy names it. The spec a revision's run is for is its return's spec."
    anchor: "3-4-a-revision-is-its-own-run"
  - id: "I-1"
    kind: invariant
    text: "No revise attempt holds a candidate in force for, counts against the attempt bound of, or supplies the first work order of the run named after the spec: after any number of revisions, a build of the ratified spec is that run's first attempt."
    anchor: "3-4-a-revision-is-its-own-run"
  - id: "V-1"
    kind: verification
    text: "Against a fixture repository and home: a return records fileItemDigest and refuses digest-unavailable when the file item cannot be read; an entry without the member is not intact; the plan request's expected is the recorded value and acceptance makes no content select call; a draft returned, revised and accepted, then ratified, is built by a plain run as attempt 1 of the spec's run, a build that states another budget is admitted, and its retry is compared with the build's own first order; a second run --revise for the same return is attempt 2 of the revision's run."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/spec_return.rs"
      - "crates/statecraft-cli/src/spec_return.rs"
---

# 135: The return records the file digest, a failed revision says failed, and a revision is its own run

## 1. Purpose

Spec 131 was built in parts from one unattended attempt, reviewed by hand.
The review raised three points where the spec's text and what can be built
disagree. The owner decided all three on 2026-12-09:

> One small amending spec for 131, covering points 1 and 2: the return
> records the file digest, and the wording says failed with the reason
> word. For point 3, measure first... If the build is refused or
> miscounted, revisions get their own run id in the same amendment. If it
> passes, keep the design and record why.

**Point 1, measured 2026-12-08 against the pinned spec-spine 0.32.0.**
`content select` answers one item digest for a `spec` selector and another
for a `file` selector over the same spec.md, and `edit-plan` guards a
`replace-unit` whose target is a `file` selector with the file item's
digest: handed the `spec` selector's, it refuses `stale-target`. Spec 131
records only the `spec` selector's digest in a return and requires the plan
to be guarded by "the return's item digest", so the requirement as written
can only refuse. The first implementation read the file item's digest at
acceptance, from the return's commit. That binds the same text, but the
value compared against is then computed when it is needed and not fixed
when the operator returned the draft.

**Point 2.** Spec 131 says a revision that fails a check is recorded
`not-accepted`. Spec 005's acceptance record has no such word: an
acceptance that minted no receipt reads `failed` with a reason, and
`not-accepted` is what the decision verbs answer when they refuse on one.

**Point 3, measured 2026-12-09** by a test through the built binary, on the
implementation as first written (a revise attempt was attempt 1 of the run
named after the spec). A draft was returned, revised by one attempt whose
acceptance read `accepted`, ratified by a commit that set `status:
approved`, and then built with `run <path> <spec-id>`:

| Asked | Answer |
|---|---|
| `run <path> <spec-id>` | refused, exit 2, `base-differs`: the run has a candidate in force, its workspace was prepared from the return's commit, and the build's base is HEAD |
| the same again | the same refusal |
| `run <path> <spec-id> --budget 20m` | refused, exit 2, `work-order-refused`: "the run was dispatched with 900 and a retry changes no member but `review`" |
| the same three, the revision left unjudged | the same three answers |

`work show` read the spec `eligible` throughout. So the build is not
miscounted, it is refused: spec 093 section 3.5 never re-bases a run with a
candidate in force, any completed revise attempt with a committed candidate
is one, and ratification is by construction a later commit than the one
returned. No verb releases it (spec 093 section 1). Before that refusal is
reached, spec 080's rule compares the build's order with the revision's.
A spec that was ever revised could not be built.

## 2. Territory

This spec establishes no file. It changes `crates/statecraft-run/` (the
return record's member, the name of a revision's run) and
`crates/statecraft-cli/` (`spec return`, `run --revise`, the acceptance of
a revision) under its two `extends` edges. Spec 131's text is not edited:
`registry relationships 131-spec-return` reports this amendment.

## 3. Behavior

### 3.1 The return records the file item digest

Spec 131 section 3.2's last condition gains a second read. Under the
repository lock and before anything is appended, `spec return` asks
`content select --revision <HEAD>` for two items of the same spec.md: the
`spec` selector's `full` projection, as before, and the `file` selector
over `specs/<spec-id>/spec.md`. Either that cannot be read refuses
`digest-unavailable`, naming spec-spine's refusal, and appends nothing.

The entry of spec 131 section 3.4 gains one member:

| Member | Value |
|---|---|
| `fileItemDigest` | the spec-155 item digest of the `file` selector's item at `commit` |

It is covered by `recordHash` as every member is. `itemDigest` stays what
it was, the `spec` selector's digest, for the readers spec 131 section 3.2
names.

**Compatibility.** An entry without `fileItemDigest` does not read: the
record is reported not intact at that line, as for any entry that does not
decode (spec 131 section 3.4), and nothing migrates it. No release of this
product has written a return, and the verb that writes one reached `main`
one pull request before this member did; a record written by a build from
between the two is removed by its operator, and the draft is returned
again.

### 3.2 What the plan is guarded by

In spec 131 section 3.8 check 3, the `replace-unit` operation's `expected`
is the return's recorded `fileItemDigest`. Acceptance makes no `content
select` call and computes no digest from the return's commit: the value the
plan is checked against was fixed when the operator returned the draft.
R-6 of spec 131 is read with "the return's file item digest" where it says
"the return's item digest".

The plan is still requested at `--revision <return commit>`. A return whose
recorded value is not the file item's digest at that commit is therefore
refused by the planner, `stale-target`, which is the guard working.

### 3.3 The word of a revision that fails a check

A revise attempt that fails a check of spec 131 section 3.8 mints no
receipt. Its acceptance record reads `failed`, spec 005's word for that,
and its reason is the closed word: `revise-out-of-scope`,
`revise-status-changed`, `revise-authority`, `revise-plan-mismatch`,
`revise-unplannable`, or the plan's own refusal word. `accept` exits 1, as
for any acceptance that is not accepted.

Spec 131's sections 3.8, R-6 and V-1 say "`not-accepted`" of such an
attempt. They are read as this record. No acceptance word is added, and
`not-accepted` remains what spec 082's verbs answer when they refuse to
act on an acceptance that does not read `accepted`.

### 3.4 A revision is its own run

A revise attempt is an attempt of the run

```
<spec-id>.<return-id>
```

for example `131-spec-return.return-000001`. Spec ids are `NNN-slug`, and
`run --revise` refuses, exit 2, `run-id-taken`, when the name it would
form is a spec id in `registry list`: a revision's run is never a spec's.

1. `run <path> <spec-id> --revise <return-id>` begins or continues that
   run, and names it in its answer as `runId`, the member every run's
   answer names its run by.
2. A repeated `run --revise` for the same return, admitted by spec 131
   section 3.7, is the run's next attempt. Every attempt of the run has the
   return's commit as its base, so spec 093 section 3.5 never refuses one.
   Spec 080's rule for a retry compares its order with this run's first,
   and spec 108's bound is counted over this run's attempts.
3. A later return of the same spec is another run.
4. The verbs that take a run id (`accept`, the review and decision verbs,
   delivery, `run show` and the rest of spec 006's table) take the
   revision's run id. Its workspace and private branch are named after it,
   as any run's are.
5. The spec a revision's run is for is its return's `spec`. Wherever the
   product reads a run's spec (binding the spec and its obligations, the
   command coverage at planning, delivery), it reads that, and never takes
   the run's id for a spec id.
6. `revisedBy` of spec 131 section 3.6 names this run and the attempt.
7. `--rework` names a run of a spec's build. Naming a revision's run is
   refused `not-held`, as a run that is not the spec's is today. A revision
   that was held is answered by `run --revise` again, or by a new return.

Nothing a revision records belongs to the run named after the spec. After
any number of revisions, a build of the ratified spec is that run's first
attempt: it has no candidate in force, its order is resolved from what the
operator gives, and its bound starts at one.

## 4. Out of scope

- Carrying a review's findings into a further revise attempt (a rework of
  a revision).
- Migrating a return record written without `fileItemDigest`.
- Changing spec 093's rule for a run with a candidate in force, spec 080's
  rule for a retry, or spec 108's count. Each is left as it is; a revision
  no longer meets them on the spec's run.
- Everything else in spec 131.

## 5. Resolved decisions

**2026-12-09: owner decision, quoted in section 1.** Points 1 and 2 are
sections 3.1 to 3.3. Point 3 was measured first, as asked, and the
measurement is section 1's table: the build is refused, so revisions get
their own run identity, section 3.4.

**2026-12-09: the run is named `<spec-id>.<return-id>`.** The name must
not be a spec id, must be a path component and a branch name, and should
say what it revises. A return id is unique in the repository, and section
3.4 refuses the one name that could also be a spec's. Naming the run after
the return alone would hide the spec from every listing of runs.

**2026-12-09: one run per return, not per attempt.** A second attempt
against the same return starts from the same commit with the same findings,
which is what a retry is, so the existing retry and bound rules apply to it
unchanged.

**2026-12-09: a required member, not an optional one.** An optional
`fileItemDigest` would need a rule for a return that lacks it, and the only
honest one is to recompute at acceptance, which is what point 1 removes.
Section 3.1 gives the compatibility answer instead.

**2026-12-09: no `amends_verification` on spec 131.** That edge redirects
`verify` for the amended spec to the amending spec's block. Spec 131's
block runs its three test targets whole, and this spec's block runs a
filtered subset of the same targets, so the edge would narrow what
`verify` runs for spec 131. Both blocks stand and both run. Section 3.3
changes how one word in spec 131's V-1 text is read; it replaces no command
of spec 131's acceptance.

## Verification

Each line is one command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-run --locked --test spec_return file_item_digest
cargo test -p statecraft-cli --locked --test spec_return file_item_digest
cargo test -p statecraft-cli --locked --test run_revise revision_run
```
