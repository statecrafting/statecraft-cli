---
id: "122-shared-shell-and-desk"
title: "The local cockpit's shell and its Desk are read views over the typed operations of one repository"
status: approved
implementation: deferred
created: "2026-12-05"
summary: >
  Specifies the shell of the local cockpit spec 039 permits (a rail of
  screens, a top bar, a Cmd K command palette whose every entry names one
  bound verb, and a thread strip) and its first screen, the Desk: pipeline
  counts, the running, to judge, landing and attested counts, the items that
  need the operator, and the local half of what moved without them. Every
  value is a pure fold over answers the CLI's typed operations already give,
  with its source shown. Nothing here writes. Five reads no verb answers yet
  are named and pointed at draft 125, which drops the first. Team and cross-repository
  views belong to the hub in the platform cell and are outside 039's
  exception; whether the cockpit may read the hub, and where the cockpit is
  built, are put to the owner.
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "007-family-envelope"
  - "027-observation-and-proposals"
  - "039-local-cockpit-authority"
  - "040-application-operations"
  - "048-run-operations"
  - "050-local-halt"
  - "053-operator-input-record"
  - "063-land-verbs"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
  - "083-loop-driver"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The shell and the Desk read only through the typed operations of spec 040 and their 007 envelopes, for the one repository the cockpit serves; no screen reads a record, a derived shard, spec-spine, GitHub or the hub directly, and no screen writes. Spec-spine and GitHub reach a screen only through the cockpit server's typed operations (draft 124): GitHub through its `land.status` operation, and spec-spine through its `registry.list` census operation, as the owner decided on 2026-12-06."
    anchor: "3-1-what-the-cockpit-reads-and-never-does"
  - id: "R-2"
    kind: requirement
    text: "Every Cmd K entry either navigates, renders the answer of one bound read verb, or shows the exact command line of one bound writing verb for the operator to run at the CLI; an entry naming no verb the binary binds is a defect, and the palette executes no writing verb."
    anchor: "3-4-the-command-palette"
  - id: "R-3"
    kind: requirement
    text: "Each run is placed in exactly one Desk bucket by the closed table of section 3.7, from its latest attempt's outcome in run list and its next word in review show; a word the table does not name is shown as unplaced, never counted."
    anchor: "3-7-the-four-counts"
  - id: "R-4"
    kind: requirement
    text: "Every number and item on the Desk names the verb and field it was folded from; a read that refused, failed or is unavailable is shown as that, with its error kind, and never as zero or as an empty list."
    anchor: "3-6-pipeline-counts"
  - id: "R-5"
    kind: requirement
    text: "Needs-you items come only from the five local sources of section 3.8, in that section's order, each with the command line that resolves it."
    anchor: "3-8-needs-you"
  - id: "V-1"
    kind: verification
    text: "From recorded --json answers of work list, run list, review show, loop show, land status and proposal list: the Desk's counts and items equal the expected fold; a refused read renders as refused, not zero; an unknown next word renders unplaced; two live attempts in one repository render as a defect; every palette entry's verb is in the binary's verb set; no request the cockpit makes while the Desk is open is a write."
    anchor: "3-10-acceptance"
    inputs:
      - "crates/statecraft-cli/src/commands.rs"
      - "crates/statecraft-cli/src/slice.rs"
      - "crates/statecraft-cli/src/loops.rs"
      - "crates/statecraft-cli/src/review.rs"
---

# 122: The local cockpit's shell and its Desk

## 1. Purpose

The owner's Control Center canvas names screens Desk, Specs, Work, Runs,
Review, Evidence, Estate and Phone around a shared shell. Spec 039 reopened
founding deferral `F-04` for exactly one interface: `statecraft dev`, a
browser cockpit serving one repository through one loopback, same-origin
server, which is a second caller of the same typed operations (spec 002
section 3.20, spec 039 sections 3.1 and 3.2). Spec 040 made those operations
callable. No spec yet says what the cockpit shows.

This spec covers these canvas rows:

| Canvas row | Here |
|---|---|
| Phone and shared shell: Rail, Top bar, Cmd K, Thread strip | sections 3.2 to 3.5, for the local cockpit only |
| Desk: Pipeline counts | section 3.6 |
| Desk: Counts: running, to judge, landing, attested | section 3.7, as views |
| Desk: the items that need the operator | section 3.8 |
| Desk: Moved without you | section 3.9, the local half only |

The rows are specified as read views: a fold over answers the CLI gives
today, with the source of each value shown. Where no verb answers what a
screen needs, the gap is named in section 3.11 with the spec that should own
it, instead of the cockpit computing it from files.

The phone is not served by this cockpit. Its surface is the platform's
(platform draft 010, served by the hub). What the phone may do (whether it
only decides or may also author, and whether dispatch is desk-only) is the
owner's deferred canvas-versus-seat question (section 5, open item 4);
nothing here depends on its answer, because the cockpit writes nothing and
dispatches nothing. The shell here
shares with it only vocabulary: the state words of section 3.7 and the
needs-you sources of section 3.8.

## 2. Territory

No file is claimed. The cockpit's server and its user interface do not exist
yet, and spec 039 section 3.3 requires a separately ratified read-only server
and protocol spec before either is built; this draft does not claim ahead of
it (decision 2026-12-05 below). The implementing change places the screens
in the crate that spec establishes and declares its `extends` edges then.

## 3. Behavior

### 3.1 What the cockpit reads and never does

1. **One repository.** The cockpit serves the registered repository it was
   started for. Every operation is called with that repository's root, as
   the CLI would be called with `<path>`. No screen names, lists or reads
   another repository, including the home's other registrations that
   `project list` returns.
2. **Only typed operations.** Each read is one of section 3.11's existing
   operations (spec 040 `statecraft_cli::application` and the verbs bound in
   `crates/statecraft-cli/src/commands.rs`), answered in the spec 007
   envelope. The cockpit never opens the run record, `.statecraft/derived/`,
   a spec file, the spec-spine binary, `gh` or the network itself.
   Spec-spine and GitHub reach a screen only through the cockpit server's
   typed operations (draft 124): GitHub through `land.status`, which reads
   it with the operator's `gh` and refuses `unavailable` offline, and
   spec-spine through the `registry.list` census (M-1, section 3.11), which
   draft 124 routes by the owner's decision of 2026-12-06 (section 5); until
   that route exists the screen shows the census `not available`. Spec 003
   section 3.1's rule holds unchanged: a fact a report does not carry is a
   named missing field, never a local reconstruction.
3. **Nothing writes.** Every screen of this spec is a query (spec 039
   section 3.2: queries do not write). A cockpit session is view-only (spec
   053 section 3.4), and this spec adds no command. Governed commands are
   spec 039 section 3.3's last slice.
4. **State words stay distinct.** Refusal before launch, process end,
   unknown outcome, acceptance and changed contract closure are shown as the
   different words the answers give (spec 039 section 3.2). An absent answer
   is never shown as success, and an absent count is never shown as 0.
5. **Provenance.** Every value carries the verb and the field it came from
   (for example `run list: runs[].attempts[].outcome`), shown on hover or
   focus, as `work list` already prints `fromField` for each row (spec 003
   section 3.1).

### 3.2 The rail

A vertical list of screens, in this order: Desk, Specs, Work, Runs, Review,
Evidence. A screen appears only when a ratified spec specifies it; until
then it is absent, not disabled. Desk is the default screen. Estate (hosts
and repositories) and the phone are not local screens (section 4). Each
entry carries at most one badge: the count of needs-you items (section 3.8)
whose resolving screen it is.

### 3.3 The top bar

Left to right, each from the read named:

| Element | Read | Shown |
|---|---|---|
| Repository | the registration of section 3.1 rule 1 (`project list`, filtered to it) | its name and root |
| Halt | `run list: halt` (spec 050) | each halted scope with operator and reason; `halt-state-unreadable` with its detail when the fold failed closed |
| Loop | `loop show: invocations`, `openSteps` (spec 083) | `loop running` with the operator while a step is open, else the last invocation's stop word and reason |
| Engine | `work list: specSpineVersion` | the spec-spine version that answered |
| Session | the server spec's session | `view only`, always, in this spec |
| Freshness | the server spec's change notice | `live`, `manual` or `offline`, and the age of the oldest answer on screen |

The repository and session elements are always present; any other element
whose read refused shows the refusal word in its place.

### 3.4 The command palette

`Cmd K` (`Ctrl K` off macOS) opens a palette searched by substring over
entry names and operands. Entries are of three classes and nothing else:

1. **Navigate**: open a rail screen, or open a run or spec by id, the ids
   coming from `run list` and `work list` (and section 3.11's census once it
   exists).
2. **Read**: call one read verb for the selected object and show its answer
   in place, with its envelope's outcome and exit code: `work list`, `work
   show`, `run list`, `run show`, `run events`, `review show`, `loop show`,
   `land status`, `proposal list`, `proposal show`.
3. **Copy a command**: for a writing verb (`run`, `loop run`, `run answer`,
   `accept`, `review run`, `review decide`, `review land`, `review hold`,
   `land open`, `land record`, `halt`, `resume`, `proposal admit`,
   `proposal acknowledge`, `proposal dismiss`), show the full
   `statecraft-cli` command line with the operands the selection supplies and placeholders for the operator
   and reason, and copy it. The palette never runs it.

Each entry names exactly one verb by its spec 006 path. The set of entries
is a static table in the implementation; a test compares its verb names to
the binary's verb set (`Verb::path`), and a name the binary does not bind
fails it.

### 3.5 The thread strip

A horizontal strip under the top bar with one chip per thread. A thread here
is a run: its attempts, its open question, its decision and its pull
request. A chip appears for each run that is `running` or has a needs-you
item, at most eight, needs-you first; a ninth and later show as `+n`.
Each chip shows the run id (which is the spec id; spec 106 section 5's run
`091-provider-qualify` is an instance), its bucket word from section 3.7 or
`needs you` with the reason word, and an age where a read gives one (an open
question's age from `run show`, spec 080 section 3.4). Selecting a chip
opens the run on the Runs screen when that screen exists, and its `review
show` answer in place otherwise.

### 3.6 Pipeline counts

Three numbers, for the repository's corpus:

| Count | Read | Fold |
|---|---|---|
| `draft` | section 3.11, M-1 | specs whose `status` is `draft` |
| `approved` | section 3.11, M-1 | specs whose `status` is `approved` and whose `implementation` is not `complete` or `n-a` |
| `ready` | `work list: eligible` | its length |

Beside `ready`, `work list: excluded` is shown as its own number, `ready
but excluded`, with each row's `reason`: a ready draft the lifecycle policy
excludes (spec 003 section 3.1.1) is not ready to build and is never added
to `ready`. Until M-1's read exists (section 3.11), `draft` and
`approved` show `not available` naming M-1; the screen never derives them
from `work list`'s ready rows.

### 3.7 The four counts

Each run in `run list` is placed in exactly one bucket by its latest
attempt and, where that attempt has an outcome, the `next` word of its
`review show` answer (spec 082 section 3.11):

| Condition, read in this order | Bucket |
|---|---|
| latest attempt `outcome` is null | `running` |
| `next` is `operator` | needs you (section 3.8), not counted here |
| `next` is `accept`, `judge` or `decide` | `to judge` |
| `next` is `rework` | `running`, sub-labelled `rework owed` |
| `next` is `deliver`, `land` or `record` | `landing` |
| `next` is `done` | `attested` |
| `next` is `closed` | none; listed in section 3.9 |
| any other word, or `review show` refused | `unplaced`, shown with the word or refusal |

`running` reads "live per the record": an attempt with no outcome is live
until reconciled (spec 003 section 3.6.1), so a supervisor that died shows
here until `run reconcile` records otherwise (section 3.11, M-5). Under
spec 003 section 3.7 a repository has at most one live attempt; two or more
null outcomes are shown as a defect, never as parallel work (`F-10` stands).

`attested` means, locally, merged and recorded with the acceptance receipt
in force (`done`), counted over the whole record; a time window needs M-3.
It does not mean admitted as platform evidence (section 5, open item 3).

### 3.8 Needs you

A list of items, each with its reason word, the run or proposal it
concerns, its source, and the command line that resolves it (section 3.4
class 3). The sources, in display order:

1. **Open questions**: an `open` question on a live attempt, from `run show`
   or `run events` (spec 080 section 3.4), oldest first, with its age; it
   expires at `questionExpirySeconds` (section 3.6 there). Resolved by `run
   answer`.
2. **Operator-required runs**: `review show` answering `next` `operator`,
   with its `nextReason` (spec 082 section 3.11; spec 106 section 3.1's
   `attempt-not-completed` among them). Resolved by the verb the reason
   names.
3. **Loop stop**: the latest invocation of `loop show`, when its stop is
   one of these spec 083 section 3.8 stops: `waiting`,
   `operator-required`, `delivery-failed`, `halted`, `refused` or `failed`
   (`idle`, `bound`, `not-armed` and `not-configured` are not items; the
   last two are admission refusals that append no `loop` record), and no
   item of source 2 already names the same run and reason. Platform draft
   011's `loop-stopped` item and cli draft 129's trigger use the same list.
4. **Owner approvals**: `land status` rows whose next action is `approve`
   (spec 063 section 3.6), with their reason.
5. **Open proposals**: `proposal list` (spec 027), resolved by `proposal
   admit`, `proposal acknowledge` or `proposal dismiss`.

A halt is shown in the top bar, not here. A source whose read refused
appears as one item naming the refusal, so an unreadable source is never
an empty list.

### 3.9 Moved without you

The local half: what this repository's loop and supervisor did that no
person did. Its items are the steps of `loop show` invocations (each step
word, its exit and reason, and the run) and the runs placed `closed` by
section 3.7.

The window starts at a mark. Until M-4 exists the mark is the start of the
latest invocation `loop show` reports. Once M-4 exists the mark is a chain
cursor (position and head hash, spec 039 section 3.2) that the browser
holds for this origin when the operator last opened the Desk; it is not
authority and holds no copy of a record. A cursor whose head hash no
longer matches its position is dropped with a notice and the latest
invocation is used.

What moved in other repositories, on other hosts or by other people is the
hub's (section 4).

### 3.10 Acceptance

The implementing change proves, each by a named test over recorded `--json`
answers of this repository's verbs (a fixture per answer, served through
the server spec's fake operations):

1. The pipeline and four counts equal the fold of sections 3.6 and 3.7 for
   a fixture holding one run in each bucket, and every `next` word of spec
   082 section 3.11 lands in its row.
2. A `review show` that refuses, and a `next` word outside the table, are
   shown `unplaced` and counted nowhere.
3. A refused `work list` renders `ready` as refused with its error kind, not
   0; a refused `land status` renders source 4 as one refusal item.
4. Two attempts with null outcomes render the section 3.7 defect.
5. Needs-you items appear in section 3.8's order and each carries a command
   line whose verb is bound.
6. Every palette entry's verb is in the binary's verb set; no class 3 entry
   issues a request.
7. With the Desk open and refreshing, the server's request log holds only
   query operations.

### 3.11 Reads: what exists and what does not

Existing, each bound in `crates/statecraft-cli/src/commands.rs` and
supporting `--json`:

| Read | Spec | Used for |
|---|---|---|
| `work list <path>` | 003 section 3.1, 3.1.1 | `ready`, `ready but excluded`, engine version, spec ids |
| `work show <path> <spec-id>` | 003 section 3.1.1; exit 1 per 006 section 3.10 | one spec's eligibility and its exclusion reason, from the palette |
| `run list <path>` | 003, 006; halt from 050 | runs, latest attempt outcome, halt state |
| `run show <path> <run>` | 003, 005; questions 080 section 3.4 | open question and its age |
| `run events <path> <run-id> [--after <cursor>]` | 048 section 3.6 | one run's records after a cursor |
| `review show <path> <run-id>` | 082 section 3.11 | `next`, `nextReason`, delivery |
| `loop show <path>` | 083 sections 3.8, 3.9 | loop state, stops, steps |
| `land status` | 063 section 3.6 | owner approvals, landing detail |
| `proposal list <path>` | 027 | open proposals |
| `proposal show <path> <id>` | 027 section 3.9 | one proposal's causal trace, from the palette |
| `project list` | 002 | the repository's registration |

Not existing; each is a refusal-shaped `not available` on screen until its
owner specifies it. Draft 125 (desk aggregate reads) takes all five and the
sixth below:

| Id | Missing read | Owner and disposition |
|---|---|---|
| M-1 | A lifecycle census: every spec's `status` and `implementation` for the repository, through the one resolved judge of spec 029. `work list` reads spec-spine's registry but reports only the ready set. | draft 125, which **drops** it: spec-spine's `registry list --json` already answers it (draft 125 section 3.1). The cockpit server reads that report as its `registry.list` typed operation (draft 124 section 3.6), as the owner decided on 2026-12-06; under section 3.1 rule 2 it is read only through that operation, never by a screen, and stays `not available` until the server exists. |
| M-2 | Every run's `review show` summary (`next`, `nextReason`, delivery) in one answer. Until it exists the Desk calls `review show` once per run whose latest attempt has an outcome; a pure read, so the fan-out is permitted. | draft 125 |
| M-3 | Record times on `run list` and `review show`: when an attempt began and ended, when a decision and a merge were recorded. The records are timestamped; no answer carries the times. | draft 125 (`review show` already carries record times; `run list` lacks them) |
| M-4 | A repository-wide event cursor: records appended to the repository's chain after a cursor, across runs and loop records. `run events` is per run. | draft 125 |
| M-5 | Whether a live attempt's supervisor is still running, distinct from a null outcome. | draft 125 |
| (server) | The read-only server and protocol: loopback binding, session, change notice, and the query operations exposed over HTTP. | draft 124 (cockpit read server), the server spec spec 039 section 3.3 requires |

`land status` takes no `<path>` and reads GitHub. Called through draft
124's `land.status` operation, a network-dependent read refused
`unavailable` offline, it receives the cockpit's repository root as its context; when
the network is unavailable its answer is shown as unavailable and every
other element keeps working, because no ordinary read may depend on the
network (spec 039 section 3.2). If the operation cannot take the root as
context, that is a sixth missing read, which draft 125 also takes (its
section 3.1: a repository operand on `land status`).

## 4. Out of scope

- Writing anything: commands, control grants (spec 053 section 3.4),
  answers, decisions, dispatch. Governed commands are spec 039 section
  3.3's last slice.
- The server, protocol, session, distribution and packaging (039 section
  3.3's other slices).
- The Specs, Work, Runs, Review and Evidence screens beyond the rail entry
  and the thread strip's link to them.
- Cross-repository and team views: the inbox, Mine and Team, the Estate of
  hosts and repositories, and the phone. They come from the hub in the
  platform cell (platform drafts 008, hub in the cell, and 011, attention
  inbox, in preparation on 2026-12-05) and are outside spec 039's
  exception, which grants nothing for a hosted panel or several
  repositories.
- Human-act signatures (platform 004 amendment A-03), platform review words
  (platform 005's approve and request-changes against spec 082's land and
  hold) and memory (`I-08`, `F-08`): nothing here records a human act, maps
  a decision word or reads memory.

## 5. Resolved decisions

**2026-12-05: no claimed territory.** The crate the screens live in is
established by the server spec, which does not exist; a draft claiming a
missing directory makes the gate refuse (`index check
--fail-on-unresolved`), and spec 102 section 2 is the precedent for naming
territory in prose and declaring edges in the implementing change.

**2026-12-05: `implementation: deferred`.** Nothing here can be built
before the server spec exists and the owner answers items 1 and 2 below, so
the draft is not offered as work. spec-spine exempts a deferred spec from
declaring territory (its spec 116), the honest answer for a spec that
cannot yet name a crate. The server spec's ratification moves it to
`pending`.

**2026-12-05: a thread is a run.** A run already joins its attempts,
question, decision and pull request on one id; no other local object does.

**2026-12-05: `rework` counts as running.** A held run under the bound is
work the loop will start again, not work waiting for a judgment; keeping
four counts avoids a fifth bucket for a short-lived state.

**2026-12-05: the palette copies writing commands.** Spec 053 section 3.4
makes a cockpit session view-only, and no command operation is specified;
showing the exact command keeps the CLI the only writer while still mapping
every verb.

**2026-12-05: absent screens are hidden.** A rail entry for an unspecified
screen would advertise behaviour no spec grants.

**2026-12-05: the Desk fans out `review show`.** One call per run is a pure
read under the same operation; M-2 removes the cost without changing a
value.

**2026-12-06 (owner's decision): spec-spine reaches the cockpit through the
server's census route.** Draft 125's open item 1 was decided as option
(a): draft 124's server reads `registry list --json` through spec 029's
one resolved judge behind a typed operation, `registry.list`. R-1 and
section 3.1 rule 2 therefore name that route as the one way spec-spine
reaches a screen; the `draft` and `approved` counts read it once it exists.

**2026-12-09 (owner's decision): the cockpit is built in this workspace.**
Former open item 2, option (a), as recommended: behind `statecraft dev`,
calling spec 040's operations in process. The dashboard repository stays
read-only as a donor of its UI contract (keyboard model, provenance hint,
source health, fixtures) and of its proposals. There is one caller of the
typed operations, one repository and one gate; the dashboard's
multi-repository view is not carried over, since spec 039 does not permit it.

**2026-12-09 (owner's decision): `attested` on the Desk means attested
locally.** Former open item 3, option (a), as recommended: locally merged and
recorded with the receipt in force (`done`), labelled `attested locally`.
Admission as evidence by the platform (option (b)) is shown when the hub can
supply it. The count is exact today and cannot claim a platform admission that
did not happen.

### Open for the owner

| Item | Options | Recommended | Consequence of the recommendation |
|---|---|---|---|
| 1. May the cockpit read the hub? This is a new `F-04` question: spec 039 forbids cross-origin operational calls and grants nothing hosted. | (a) never; (b) the cockpit links to the hub's own origin by top-level navigation, with no call and no token in the `dev` process; (c) the `dev` process reads the hub with the device login of spec 038 | (b), decided when the hub's spec is ratified and a person can sign in to the cell | The Desk stays local and offline-safe; Mine, Team and the inbox stay the hub's screens; no hub credential enters the cockpit. |
| 2. Where is the cockpit built? `~/DevWork/statecraft-dashboard` (revision `d65b43c`, MIT, ungoverned) is a working read-only prototype, but it spans four repositories, shells out to `statecraft-cli`, spec-spine and `gh`, and keeps its own snapshot. | Closed by the owner on 2026-12-09 (section 5): option (a), in this workspace, behind `statecraft dev`, calling spec 040's operations in process | (a) | Kept as a numbered row so later references stay stable. |
| 3. What does `attested` mean on the Desk? | Closed by the owner on 2026-12-09 (section 5): option (a) now, labelled `attested locally`; option (b) when the hub can supply it | (a) | Kept as a numbered row so later references stay stable. |
| 4. Canvas or seat: which surface authors and dispatches? The canvas has the phone decide only and dispatch from the desk only; the seat direction may let a phone or host author or dispatch. The owner deferred this on 2026-12-05. | (a) the canvas: the phone decides and authors nothing, and dispatch is desk-only; (b) the seat: authoring and dispatch are not tied to a desk surface | none: this draft takes no position, and no behaviour here rests on either answer | The cockpit stays read-only either way; whichever surface may write is specified by the spec that grants the write. |
