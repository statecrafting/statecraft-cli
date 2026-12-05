---
id: "120-parallel-lanes"
title: "Several attempts run at once, each in its own lane, admitted only when spec-spine's collision report and the lanes' touched paths say their footprints do not meet"
status: draft
implementation: pending
created: "2026-12-05"
summary: >
  Amends specs 002, 003, 006, 048, 050 and 083, and proposes how founding
  deferral F-10 closes for parallelism. Spec 003 section 3.7 allows one live
  attempt per registered repository. This spec replaces that bound with
  lanes: a lane is one in-flight run in one repository on one host, with its
  own workspace, work order budget and adapter. A second lane in a
  repository is admitted only when spec-spine's collision report
  (`registry plan --json`, member `overlaps`, spec-spine spec 072) pairs its
  spec with no open lane's spec, both specs declare a path territory, and no
  open lane has touched the candidate's territory. Unknown scope admits a
  lane only alone. A scope compare classifies each lane's touched paths
  against its spec's owned units and the other lanes. A host quota bounds
  live lanes across repositories, and a host pause stops new admissions.
  This draft cannot be ratified until the owner records F-10's condition
  "a single-repository loop that works" as met.
amends:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "048-run-operations"
  - "050-local-halt"
  - "083-loop-driver"
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "048-run-operations"
  - "050-local-halt"
  - "063-land-verbs"
  - "080-work-order-and-questions"
  - "083-loop-driver"
  - "085-delivery-completes-the-spec"
  - "094-run-dry-run-and-run-path-doctor"
  - "095-gateway-usage-and-spend-limits"
  - "105-cross-spec-edit-held"
obligations:
  - id: "B-1"
    kind: requirement
    text: "A lane is opened by a durable lane-open record appended to the repository's run chain before the run's first intent, names the host, the repository, an ordinal from 1 to the project's lanes.max, the spec, the run, the adapter and the work order digest, and is closed only by a lane-close record when the run's pull request is recorded merged or closed or an operator releases it."
    anchor: "3-1-a-lane"
  - id: "B-2"
    kind: requirement
    text: "Admission applies the conditions of section 3.3 in order and refuses with exit 2 at the first that fails, naming the reason and appending nothing; with no other lane open in the repository the territory conditions are skipped and the lane is admitted alone."
    anchor: "3-3-admission"
  - id: "B-3"
    kind: requirement
    text: "With another lane open, the candidate is refused territory-overlap when one registry plan --json read at the base lists an overlaps pair of the candidate's spec and an open lane's spec, naming the pair and every unit the report gives, and is refused plan-unavailable when that read is refused or unreadable; no footprint is computed by this product."
    anchor: "3-4-the-collision-report"
  - id: "B-4"
    kind: requirement
    text: "A spec with no ownership-bearing unit, with any identity-bearing unit, or absent from the ready set of that read has unknown scope; it is admitted only when no other lane is open, and while its lane is open every other admission is refused lane-exclusive."
    anchor: "3-5-unknown-scope"
  - id: "B-5"
    kind: requirement
    text: "Scope compare classifies every path a lane touched against its base as own, shared-output, other-spec, other-lane or unclaimed using spec-spine index owner at a named commit, and gives the lane one verdict, held, strayed, collides or unknown; it writes nothing."
    anchor: "3-6-scope-compare"
  - id: "B-6"
    kind: requirement
    text: "A candidate whose owned units contain a path an open lane has touched is refused touched-by-lane, and an open lane whose scope compare is unknown refuses every other admission scope-unknown."
    anchor: "3-3-admission"
  - id: "B-7"
    kind: requirement
    text: "The host limits in home.json only lower what a project allows: live lanes on the host, live lanes per adapter, and the sum of live cost limits; a cost cap admits only a work order carrying a cost limit."
    anchor: "3-7-hosts-and-quotas"
  - id: "B-8"
    kind: requirement
    text: "An engaged host pause refuses every lane admission on the host, in every registered repository, host-paused, and changes no open lane."
    anchor: "3-8-host-pause-and-doctor"
  - id: "B-9"
    kind: requirement
    text: "Each loop run invocation holds one lane lock, carries only its own lane's runs, skips a ready row refused for territory and takes the next, and stops before land open with operator-required scope-collides when its lane's verdict is collides."
    anchor: "3-9-the-loop-driver"
  - id: "I-1"
    kind: invariant
    text: "With the project's lanes member absent or lanes.max equal to 1, every verb behaves as spec 003 section 3.7 and spec 083 specify today."
    anchor: "3-10-one-lane-is-today"
  - id: "V-1"
    kind: verification
    text: "In an isolated home over a fixture corpus: two specs with disjoint file territory run as two live lanes; a pair the overlaps report names is refused territory-overlap; a spec with no ownership units is admitted alone and then refuses a second lane-exclusive; a lane that touches the candidate's territory refuses it touched-by-lane; a host pause refuses a third admission and leaves both lanes live; with lanes absent a second run is refused as today."
    anchor: "3-3-admission"
    inputs:
      - "crates/statecraft-run/src/lock.rs"
      - "crates/statecraft-run/src/record.rs"
      - "crates/statecraft-loop/src/driver.rs"
---

# 120: Parallel lanes

## 1. Purpose

The canvas has two rows no spec owns:

- **Work, "Parallel dispatch, lanes, scope compare"**: several attempts in
  flight at once, each visible as a lane, and a per-lane comparison of what
  it touched against what its spec owns and what the other lanes touch.
- **Estate, "Lanes, doctor, pause host, quota"**: per host, the lanes it
  runs, a doctor that says whether it can run another, a pause that stops
  new work arriving, and a quota.

Today neither can exist. Spec 003 section 3.7 bounds the product at one live
attempt per registered repository, with the workspace as the lock, and says
parallelism reopens "by consuming an upstream report rather than inventing a
format". Founding deferral `F-10`
(`docs/decisions/00-founding-decisions.md` section 4) defers scheduling
across repositories, parallelism and any work queue on two conditions. One,
a spec-spine release carrying spec 072's collision report, was met by
`v0.20.0` on 2026-09-17 (`C-16`), and the pin `=0.32.0` carries it. The
other, **a single-repository loop that works**, is not recorded as met; spec
083 calls itself "the single-repository loop `F-10` waits for, not the end
of that deferral", and its section 4 sketches what lanes need: a pick that
takes more than one row by consuming the collision report, a per-lane loop
lock and live-attempt check, a base per lane, and a lane in the loop record.

This spec is that sketch made precise. It states plainly what blocks it:
**it cannot be ratified until the owner records in the founding record's
section 5 that a single-repository loop works** (section 6, item 1).

A third row is a dependency, not covered here: **Review, "Scope held"**.
Nothing refuses a candidate that changes paths its spec does not own.
`crates/statecraft-acceptance/src/delta.rs` maps spec-spine's change
classes onto authority-set members and refuses a report that does not cover
the changed paths (`uncovered_path`), but it never compares a changed path
with the work order's spec's territory; spec 105 refuses only another
spec's `spec.md`. Section 3.6's scope compare is a report, and section 3.11
names who should own the refusal.

## 2. Territory

No file is claimed. A draft that declared `extends` edges would make the
gate refuse every change to those crates until ratification (the precedent
of spec 102 section 2). The implementation pull request declares them:

- `crates/statecraft-run/` (spec 003): the `lane` record subject, its fold,
  the lane and record locks of section 3.2, and admission.
- `crates/statecraft-environment/` (spec 002): the project block's `lanes`
  member and `home.json`'s `host` member.
- `crates/statecraft-loop/` (spec 083): the lane lock and the pick.
- `crates/statecraft-cli/` (spec 006): the verbs of section 3.12, scope
  compare's reads of `spec-spine` and Git, and the `lanes` section of
  `doctor`.

## 3. Behavior

### 3.1 A lane

A **lane** is one in-flight run in one registered repository on one host.
"Host" is owner direction 2026-11-18/19's word for a machine that runs
agents; here it means one product home. A lane carries:

| Member | Value |
|---|---|
| `lane` | `<ordinal>`, 1 to the project's `lanes.max`; unique among the repository's open lanes. |
| `host` | A random identifier minted into the product home when it first opens a lane, never a host name. No host identity exists today (section 3.11). |
| `repository` | The registration identity of spec 002 section 3.1. |
| `spec`, `run` | The spec the run builds and the run's id. |
| `adapter` | The adapter of the run's work order (spec 080 section 3.1). |
| `workOrder` | The work order's digest; its budget, token and cost limits (specs 080 and 095) are the lane's budget. |
| `scope` | `known` or `exclusive` (section 3.5). |

The workspace is the run's own (spec 003 section 3.2), so lanes never share
one. A lane is **open** from its `lane-open` record to its `lane-close`
record. It is **live** while its run has a live attempt; an open lane whose
attempt has ended still holds its territory, because its candidate has not
landed. `lane-open` is appended before the run's first intent, in the same
hold of the record lock. `lane-close` is appended when `land record` records
the delivered pull request `merged` or `closed` (spec 063, spec 082 section
3.11), or by `lane release` (section 3.12). A run started before this spec
has no lane record; it reads as lane 1, open while its `next` is neither
`done` nor `closed`.

### 3.2 Locks

Spec 003 section 3.1.4 rule 7's repository lock is held by `run` for an
attempt's whole life. Two lanes cannot both hold it, so it splits:

1. The **record lock**: the same file, taken for each append to the
   repository's chain and released after the append is durable. A writer
   re-reads the chain's head under it before appending; the in-memory head
   of spec 003 section 3.3 is a cache valid only inside one hold.
2. The **lane lock**: one advisory lock per open lane, in the product home
   beside the record lock, held by the supervising process from the run's
   first intent until its attempt's outcome is durable, released by the
   operating system when the process ends.

`override grant` and `override revoke` refuse while any lane lock of the
repository is held, so the journal still never changes while an attempt is
supervised. Sections 3.5.1 and 3.6.1 of spec 003 take the lane lock of the
attempt they act on and the record lock for each append.

### 3.3 Admission

`run`, spec 048's launching operations, and `loop run`'s pick each apply
these in order and refuse, exit 2, appending nothing, at the first that
fails:

| # | Condition | Reason |
|---|---|---|
| 1 | No host pause is engaged (section 3.8). | `host-paused` |
| 2 | No halt of `run-admission` (spec 050); when `lanes.max` exceeds 1, no halt of `dispatch` either (spec 050 section 3.2's existing scope, given effect below). | `halted`, naming the scope |
| 3 | The spec is in no open lane of the repository. | `spec-in-lane`, naming the lane |
| 4 | Fewer than `lanes.max` lanes are open. | `lanes-full` |
| 5 | The host limits of section 3.7 admit one more live lane. | `host-quota`, `adapter-quota`, `cost-limit-required` or `cost-quota` |
| 6 | No open lane is `exclusive`. | `lane-exclusive`, naming it |
| 7 | No other lane is open; otherwise conditions 8 to 10 hold. | admitted alone |
| 8 | The candidate's scope and every open lane's scope are known (section 3.5), and no open lane's scope compare verdict is `unknown` (section 3.6). | `scope-unknown`, naming the spec or lane and why |
| 9 | The collision report is read (section 3.4) and pairs the candidate with no open lane. | `plan-unavailable` when the read is refused or unreadable; else `territory-overlap`, naming the pair and units |
| 10 | No open lane's touched paths (section 3.6) fall in the candidate's owned units. | `touched-by-lane`, naming the lane and the first path |

Admission is decided and `lane-open` appended in one hold of the record
lock, so two admissions cannot both pass condition 9 against the same open
set. Spec 003 section 3.6's unresolved attempt counts as live in its lane.

Condition 2 amends spec 050 section 3.2 and adds no scope name: lanes are
the dispatcher its `dispatch` row anticipates, so with `lanes.max` above 1
a halted `dispatch` refuses admission. With `lanes.max` at 1 it still
refuses nothing, as spec 050 says today.

### 3.4 The collision report

The report is spec-spine's, never this product's: `spec-spine registry plan
--json`, member `overlaps`, an array of `{ "specs": [a, b], "units": [...] }`
with the two ids ascending and each unit's identity string, for every pair
of **ready** specs whose ownership-bearing units intersect (spec-spine spec
072 sections 3.1 to 3.3; `Overlap` in `crates/spec-spine-core/src/query.rs`).
It is omitted when empty (072 section 3.6). Units come from `establishes`,
`extends`, `refines`, scoped `supersedes`, `co_authority` and `constrains`;
`references` never contributes. A path unit and a subtree containing it
intersect; a path unit and a symbol are never compared.

Admission reads it once, at the base the run will take (spec 083 section
3.7), by the pinned binary. A refused or unreadable read refuses admission
at condition 9 with `plan-unavailable`. The report is a lower bound: spec-spine
says so on the count line, and it names no shared output (072 section 4).
An absent pair is therefore never read as safety; section 3.6 is the
runtime check that the declaration held, and section 3.9 rule 4 handles the
shared outputs at land.

### 3.5 Unknown scope

The report can only see what a spec declares. A spec's scope is **unknown**
when any of these holds, read from `registry show <id> --json`:

1. It has no ownership-bearing unit. Every draft in this corpus is in this
   state by the convention of spec 102 section 2, and on 2026-12-05 three of
   the five ready specs (096, 101, 102) declare no unit, so the report pairs
   them with nothing.
2. It has an identity-bearing unit (`symbol`, `crate`, `module`), which 072
   section 3.2 never compares with a path.
3. It is not in the ready set of the read, so the report cannot pair it.

A spec with unknown scope is admitted only alone (condition 7) and its lane
is recorded `exclusive`. Nothing infers a territory for it: not from its
prose, its section 2, nor a previous run's diff.

### 3.6 Scope compare

Scope compare is what a lane's canvas row shows. For one open lane it reads:

1. **Touched paths**: `git diff --name-status <base>` in the run's
   workspace plus untracked files Git does not ignore, and, once a candidate
   commit exists (spec 084), that commit's diff against the base. Renames
   count both paths.
2. **Owners**: for each path, `spec-spine index owner <path> --json` in the
   operator's checkout, never the workspace, since the candidate's shards are
   the candidate's claim about itself. The answer names the commit it was
   read at; when that differs from the run's base the row is marked
   `base-moved`.
3. **Other lanes**: the open lanes' specs and their touched paths.

Each path takes the first class that applies:

| Class | When |
|---|---|
| `other-lane` | Another open lane's spec owns it, or another open lane touched it. |
| `own` | Its owners include the lane's spec, or it is that spec's `spec.md`. |
| `shared-output` | A `generated` entry of the landing policy (spec 063 section 3.1) declares it. |
| `other-spec` | Only specs with no open lane own it. |
| `unclaimed` | No spec owns it. |

The lane's verdict: `collides` if any path is `other-lane`; else `strayed`
if any is `other-spec` or `unclaimed`; else `held`. `unknown`, with the
reason, when the workspace, Git or `index owner` cannot be read; unknown is
never reported as held. A new file the candidate's own `spec.md` adds to its
`establishes` reads `unclaimed` at the base, and is reported with
`claimedByCandidate: true` rather than reclassified.

Scope compare writes nothing and refuses nothing by itself. It feeds
admission condition 8 (an `unknown` verdict), condition 10 (touched paths)
and section 3.9 rule 3.

### 3.7 Hosts and quotas

The project's committed declaration says how many lanes a repository allows:

```json
"project": { "lanes": { "max": 2 } }
```

`max` is 1 to 8. Absent, it is 1. Only the committed project layer supplies
it, read at the base, as spec 083 section 3.2 reads `loop`.

The host says what it can carry, in `home.json` (spec 002 section 3.16's
personal layer), and only ever lowers:

```json
"host": { "lanes": { "live": 3, "by_adapter": { "claude-code": 2 }, "cost_usd": 20 } }
```

| Member | Bounds | Absent |
|---|---|---|
| `live` | Live lanes on this host across every registered repository, 1 to 32. | No host bound beyond each project's. |
| `by_adapter` | Live lanes per adapter name. | No per-adapter bound. |
| `cost_usd` | The sum of the cost limits (spec 095) of the live lanes, including the candidate's. | No cost bound. |

With `cost_usd` set, a work order without a cost limit is refused
`cost-limit-required`: an unbounded lane cannot be summed. Spend actually
recorded is not the measure; limits are, because a spend limit is the only
number always present before the attempt.

Lanes in different repositories are never compared by territory: each
repository's collision report covers its own corpus only. The host quota is
the only thing that binds them together.

### 3.8 Host pause and doctor

These exist here only as far as admission needs them; host mode, its
worker and its remote control belong to draft 121.

**Pause.** `host pause <operator> --reason <text>` appends an entry to a
hash-linked host record in the product home; `host resume <operator>` lifts
it. While engaged, admission condition 1 refuses in every repository on
this host. Open lanes continue; stopping one is spec 050's halt or spec
048's abort, per repository, as today. An unreadable or unverifiable host
record refuses admission `host-state-unreadable`, as spec 050 treats its
own.

**Doctor.** `doctor` (spec 002 section 3.5) gains a `lanes` section beside
spec 094's `runPath`, one entry per fact:

| Fact | Present when |
|---|---|
| `hostRecord` | The host record reads and verifies; reports paused or not. |
| `laneLocks` | Every open lane with a live attempt has its lane lock held, and no lane lock is held without an open lane. |
| `quota` | The host limits parse; reports live lanes against each. |
| `collisionReport` | The pinned spec-spine answers `registry plan --json` in each registered repository with open lanes. |

Each is `present`, `absent`, `refused` or `unknown`, as spec 094 section 3.5
defines them; any other than `present` is a finding, exit 1. `doctor`
repairs nothing.

### 3.9 The loop driver

Spec 083 changes as its section 4 anticipated:

1. **One invocation, one lane.** `loop run` takes the lowest free lane lock
   from 1 to `lanes.max` in place of the loop lock; with none free it is
   refused `loop-held`. Lane 1's lock is spec 083's loop lock. Its delivered
   runs first rule (083 section 3.4 rule 1) carries only runs whose lane
   record names its lane.
2. **The pick consumes the report.** A ready row refused at admission
   condition 3, 6, 8, 9 or 10 is skipped and the next row is tried. When
   every admitted row was skipped the stop is `idle`, reason
   `territory-held`. A refusal at conditions 1, 2, 4 or 5 stops at once:
   `halted` (`host` or the scope), or `bound`, reason `lane-quota`.
3. **Scope before land.** Before `land open` the driver reads its lane's
   scope compare. `collides` stops `operator-required`, `scope-collides`.
   `strayed` does not stop: whether a strayed candidate lands is review's
   question (section 3.11).
4. **Shared outputs at land.** Two lanes that each regenerate
   `.statecraft/derived/` or a lockfile are fresh alone and stale together
   (AGENTS.md, "The merge queue"), and under spec 085 delivery every
   delivered candidate edits its `spec.md` and so regenerates shards. The
   second lane's pull request then reads `update` in `land status` and the
   driver stops `operator-required`, `land-update`, as spec 083 section 3.6
   already says. Lanes therefore build in parallel and land in series; the
   restack is a person's `land restack` (section 6, item 4).
5. **The base step** (083 section 3.7) runs under a base lock beside the
   lane locks, so two lanes never fetch and fast-forward the shared
   checkout at once. No per-lane checkout is needed: each run already has
   its own workspace.
6. **The loop record** names the lane in each `loop` record and step intent.

### 3.10 One lane is today

With `lanes` absent or `lanes.max` 1, condition 4 admits one open lane, the
loop holds lane 1's lock, which is the loop lock, and every verb answers as
spec 003 section 3.7 and spec 083 do. The only change visible is the lane
record and the split of the repository lock, neither of which an operator
sees.

### 3.11 Surfaces

Read surfaces that exist today:

| Surface | Owner | Used for |
|---|---|---|
| `spec-spine registry plan --json`, `overlaps` | spec-spine 072 | Admission condition 9. |
| `spec-spine registry show <id> --json` | spec-spine's registry | Section 3.5. |
| `spec-spine index owner <path> --json` | spec-spine 048 | Section 3.6. |
| `work list`, `run show`, `run events`, `loop show`, `review show` (`--json`) | specs 003, 006, 083, 082 | The open run set and each run's `next`. |
| `land status --json` | spec 063 section 3.6 | Section 3.9 rule 4. |
| `doctor`, `runPath` | specs 002, 094 | Section 3.8. |
| `halt` record, `run-admission` and `dispatch` | spec 050 | Condition 2. |

Surfaces that do not exist, and who should own them:

| Surface | Owner |
|---|---|
| The `lane` record subject, `lane list`, `lane show`, `lane release`, the host identifier | this spec; draft 121 may take the identifier |
| `host pause`, `host resume`, the host record, `doctor`'s `lanes` section | this spec, until draft 121 absorbs it |
| A refusal of a candidate whose changed paths leave its spec's territory (canvas Review, "Scope held") | an amendment of specs 005 and 082, in the manner of spec 105 |
| A lane view in the hub and on the phone | the platform's hub spec; the phone only reads it |
| Cross-repository ordering | none yet; `F-10` keeps it (section 4) |

### 3.12 Verbs

```
statecraft-cli lane list [--json]
statecraft-cli lane show <path> <lane> [--json]
statecraft-cli lane release <path> <lane> <operator> --reason <text>
statecraft-cli host pause <operator> --reason <text>
statecraft-cli host resume <operator>
```

`lane list` reads every registered repository on this host: per open lane,
the members of section 3.1, live or not, the run's `next`, the verdict of
section 3.6, and the host limits with their use. `lane show` adds every
touched path with its class and owners. Both write nothing. `lane release`
appends `lane-close` with the operator and reason for a lane whose attempt
is not live (refused `lane-live` otherwise); the run is unchanged, and
continuing it later needs admission again. None of these is ever run inside
a run attempt (spec 063 section 3.9's test).

## 4. Out of scope

- **Cross-repository ordering, and any work queue.** That the platform's
  spec needs a CLI release is not known here; `F-10` keeps both.
- **Host mode**: the worker, remote dispatch, the hub's view of hosts and
  the phone. Draft 121. Dispatch stays desk-only (the canvas's
  position; the owner has not yet ruled on it).
- **A footprint format.** Nothing here declares or infers territory; spec
  003 section 3.7 forbids it and section 3.5 refuses instead.
- **Refusing a strayed candidate** (section 3.11).
- **Splitting a crate-wide claim.** Most amending specs here extend a whole
  crate directory, so in this repository most pairs collide (on 2026-12-05
  the report pairs 080 and 091 on `crates/statecraft-cli/` and
  `crates/statecraft-adapter-claude-code/`). Narrower claims are each
  spec's business.
- **Spend actually recorded as a quota measure** (section 3.7).

## 5. Resolved decisions

**2026-12-05: consume `overlaps`, never compute.** Spec 003 section 3.7 and
`F-10` both say parallelism reopens by consuming spec-spine's report. The
verb is `registry plan --json`; there is no separate collision verb, and
`overlaps` covers ready specs only, which is why a spec outside the ready
set has unknown scope.

**2026-12-05: unknown scope runs alone, it is not refused.** Refusing it
would forbid every draft in this corpus from running at all; admitting it
beside others would read an empty declaration as disjoint territory.

**2026-12-05: a lane holds territory until its pull request lands.** The
collision that matters is at land, not during the attempt, so an attempt
that ended does not free its territory.

**2026-12-05: the repository lock splits.** Rule 7 held one lock for an
attempt's life; two lanes need two supervision locks and one short append
lock over one chain.

**2026-12-05: one invocation per lane, one shared checkout.** Spec 083
section 4 expected a checkout per lane. Runs already get their own
workspace, so a base lock over the shared checkout is enough, and each
driver stays the sequential driver spec 083 specifies.

**2026-12-05: host limits only lower.** Spec 002 section 3.16 lets the
personal layer supply no value a project requires; a host can carry less
than a project allows, never more.

**2026-12-05: ownership is read at the operator's checkout.** The
workspace's shards are the candidate's claim about itself, which is the
thing being compared.

**2026-12-05: no `extends` edges in the draft** (section 2), by spec 102's
precedent.

## 6. Open for the owner

1. **Record `F-10`'s condition met, or not.** This draft cannot be ratified
   until the founding record's section 5 records "a single-repository loop
   that works" as met; spec-spine's collision report is already available.
   Recommendation: record it once `loop run` has carried at least one spec
   from `run` to a merged pull request with no person typing a verb, and
   cite that invocation's `loop show`. The same entry should say `F-10`
   closes for parallelism within a repository and host quotas across
   repositories, and stays open for cross-repository ordering and work
   queues.
2. **The default `lanes.max`.** Recommendation: 1 when absent, so adopting
   this spec changes nothing until a project commits a higher value.
3. **Whether a cost cap requires a cost limit.** Recommendation: yes
   (section 3.7); the alternative admits lanes whose spend cannot be summed.
4. **Whether `loop run` may call `land restack`** when a sibling lane's
   merge leaves its pull request `update` and every conflict is a declared
   `generated` path. Spec 063 section 3.5 rule 2 aborts on any authored
   conflict and rule 4 refuses a changed authored diff, but a restack pushes,
   so it needs an `F-02` narrowing. Recommendation: allow it under those two
   rules, as a separate amendment once lanes run, since without it two lanes
   in one repository land only with a person between them.
5. **Who owns "Scope held".** Recommendation: an amendment of specs 005 and
   082, shaped like spec 105, that makes a candidate with an `other-spec` or
   unclaimed path (not `claimedByCandidate`) an authority change.
