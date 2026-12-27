---
id: "125-desk-aggregate-reads"
title: "The reads the Desk lacks, each a --json answer of a verb that writes nothing: every run's review summary, attempt times, a repository-wide record cursor, live-attempt supervision, and land status for a named repository"
status: approved
implementation: complete
created: "2026-12-05"
summary: >
  Amends specs 003, 006, 048, 063 and 082. Draft 122 (shared shell and desk)
  names five reads no verb answers (its section 3.11, M-1 to M-5) and a
  possible sixth. M-1, a lifecycle census, is already answered by
  spec-spine's own registry report and is dropped. The rest become verbs or
  members a script, a host's reporter and the cockpit can call without a
  server: `review list`, one row per run with what `review show` answers;
  `startedAt` and `endedAt` on every `run list` attempt; `record events`, the
  repository's whole chain after a cursor of position and record hash;
  `run supervision`, whether a live attempt's supervising process still
  holds a per-attempt lock, distinct from its having no outcome; and
  `land status <path>`. Each is a query: it appends no record and creates or
  changes no file.
amends:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "048-run-operations"
  - "063-land-verbs"
  - "082-judges-and-decision"
extends:
  # The repository-wide cursor and its fold, beside `run events`' own.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # `record events`, its operation, its binding and its rendering.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # Section 3.7: `land status` of a named directory.
  - { spec: "063-land-verbs", unit: { kind: directory, path: "crates/statecraft-land/" }, nature: additive }
depends_on:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "007-family-envelope"
  - "039-local-cockpit-authority"
  - "040-application-operations"
  - "048-run-operations"
  - "063-land-verbs"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "106-loop-stop-and-operator"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Each read of this spec is a spec 040 callable operation bound as a verb with --json in the spec 007 envelope; it appends no record, creates or changes no file in the target or the product home, and holds no lock in a way that can make a writing verb refuse or fail."
    anchor: "3-2-rules-every-read-here-keeps"
  - id: "R-2"
    kind: requirement
    text: "review list <path> answers one row per run, in run list's order, whose next, nextReason, acceptance, decision, delivery and attempts members equal what review show answers for that run from the same opened chain; a run the fold lists with no attempt is a row marked unanswered no-attempt, never omitted."
    anchor: "3-3-every-run-s-review-summary"
  - id: "R-3"
    kind: requirement
    text: "Every attempt row of run list carries startedAt, the envelope timestamp of the attempt's first prepare-workspace intent, and endedAt with endedBy, the timestamp and kind of the record that gave it its outcome (an attempt outcome or a conclusive reconciliation), both null while it has none; each is the recorded string, never a value from the reader's clock."
    anchor: "3-4-attempt-times-on-run-list"
  - id: "R-4"
    kind: requirement
    text: "record events <path> answers the repository chain's records after a cursor of position and record hash, in chain order, each with its position, record hash, identity, timestamp and payload, at most --limit of them, with the next and head cursors; a cursor whose position holds another hash is refused cursor-mismatch and one past the head cursor-ahead, exit 2."
    anchor: "3-5-the-repository-s-record-after-a-cursor"
  - id: "R-5"
    kind: requirement
    text: "Every process that appends an attempt intent and supervises the attempt holds that attempt's supervision lock, taken blocking before the intent is appended and held until the outcome is durable; run supervision <path> reports each attempt the fold holds live as running, ended, not-recorded or unreadable by a non-blocking shared lock on a file it opens read-only and never creates."
    anchor: "3-6-whether-a-live-attempt-is-still-supervised"
  - id: "R-6"
    kind: requirement
    text: "land status takes an optional <path> and, when given, reads that directory everywhere it read the current directory; without it its answer is unchanged."
    anchor: "3-7-land-status-for-a-named-repository"
  - id: "V-1"
    kind: verification
    text: "Over fixture chains: each review list row equals the matching review show answer's members, including a refused attempt answering operator attempt-not-completed and a run with no attempt; run list times equal the envelope timestamps and are null for a live attempt; record events pages a chain to its head by next cursors without a gap or repeat and refuses a mismatched and an ahead cursor; run supervision reads running while a test process holds the lock, ended after it exits without an outcome, not-recorded with no lock file; land status with a path equals land status run in that directory; no read changes the chain bytes or the home's file set."
    anchor: "3-9-acceptance"
    inputs:
      - "crates/statecraft-cli/src/decision.rs"
      - "crates/statecraft-cli/src/slice.rs"
      - "crates/statecraft-run/src/operation.rs"
      - "crates/statecraft-run/src/lock.rs"
      - "crates/statecraft-land/src/status.rs"
---

# 125: The reads the Desk lacks

## 1. Purpose

Draft 122 (cli draft 122, shared shell and desk) specifies the Desk as a
fold over answers the CLI gives, and its section 3.11 names what no verb
answers: M-1 a lifecycle census, M-2 every run's `review show` summary in
one answer, M-3 record times, M-4 a repository-wide event cursor, M-5
whether a live attempt's supervisor is still running, and possibly a sixth,
`land status` for a named repository. Until each exists the Desk shows
`not available` in its place.

These are reads, not screens. Each is specified here as the `--json` answer
of a CLI verb, so the same answer serves a script, a host's heartbeat (cli
draft 121 reads live attempts from `run list --json`) and the cockpit
server (cli draft 124, in preparation, which will serve these operations
over loopback). Nothing here needs that server.

## 2. Territory

No file is claimed. The reads are folds in `crates/statecraft-run/`
(spec 003's) and `crates/statecraft-review/` (spec 082's), their verbs and
operations in `crates/statecraft-cli/` (spec 006's), the supervision lock in
`crates/statecraft-run/src/lock.rs` and the launch path, and `land status`
in `crates/statecraft-land/` (spec 063's). The implementing change declares
the `extends` edges for these units, as spec 102 section 2 does; a draft
that carried them would make the gate refuse every change to those crates
until ratification.

## 3. Behavior

### 3.1 What already answers, and M-1

**M-1 is dropped.** spec-spine 0.32.0, the pinned release, answers it:
`registry list --json` carries every spec's `status` and `implementation`
(`items[].status`, `items[].implementation`, and filters `--status` and
`--implementation`), and `registry status-report --json` counts specs by
status. Measured on this corpus on 2026-12-05: 108 rows, each with both
fields. The CLI already reads `registry list --json` in `work list`
(spec 003 section 3.1.2, `CorpusReport::lifecycle`) and keeps only the
ready rows. Draft 122's `draft` and `approved` counts are a count over that
report. The cockpit gets them as the owner decided on 2026-12-06 (section
5): draft 124's server reads `registry list --json` through spec 029's one
resolved judge, as `work list` does, behind a typed operation it routes as
`registry.list`, and draft 122 cites that route; no census verb is
specified here.

**M-3 is half answered.** `review show --json` already carries a record
time on every record it renders: `acceptance.at`, `decision.at`,
`verdicts[].at` and `delivery.records[].at` (the `Recorded` type of spec
082's fold, `at` being the record's envelope timestamp). What lacks times is
`run list`: `AttemptRowView` carries `number`, `baseCommit`, `outcome`,
`admission`, `reconciliation`, `witnessPosture` and `stop`, and the fold
(`session::runs`) reads `Chain::entries`, which drops the envelope.

What each remaining read lacks today:

| Id | Answers today | Lacks |
|---|---|---|
| M-2 | `review show <path> <run-id>`, one run per call (spec 082 section 3.11) | every run in one answer, from one opened chain |
| M-3 | the times above | `run list` attempt start and end |
| M-4 | `run events <path> <run-id> [--after <n>]` (spec 048 section 3.6): one run's records, cursor a bare position | records of every run and of no run (loop, halt and repository records), a record hash in the cursor, the record's time and hash |
| M-5 | a null `outcome`; `run reconcile` observes the provider pid from `launched.json` | any observation of the supervising process: the repository lock is held by every writer, not only the supervisor, and probing it could make a concurrent writer refuse `lock-busy` |
| sixth | `land status [--repo <owner/name>]` (spec 063 section 3.6) | a repository operand: the binding passes `.` to `statecraft_land::status::run` |

### 3.2 Rules every read here keeps

1. **A query.** It appends no record, creates, truncates or rewrites no
   file in the target or the product home, and never holds a lock in a way
   that can make a writing verb refuse or fail (section 3.6's shared hold
   can only delay a blocking take). Opening the chain is spec 003's existing read (it verifies the
   hash links and reports a torn tail; it repairs nothing).
2. **An operation.** Each is a callable operation in
   `statecraft_cli::application` under spec 040 section 3.1 (operands and
   the home and repository context in, `render::Answer` out), bound as a
   verb under spec 006, so the binary and a second caller render the same
   007 envelope.
3. **Registered.** Every `<path>` is resolved through the registration as
   `run list` resolves it; an unregistered path is refused exit 2 before any
   read. `land status` is the exception of section 3.7.
4. **Exit codes** are spec 006 section 3.3's: 0 answered; 1 a finding
   where a section names one; 2 refused, nothing read past the refusal; 3
   usage; 4 the chain did not open or verify.
5. **No reconstruction.** A value the record does not hold is `null` or a
   named absence word, never a value from the reader's clock or a guess.

### 3.3 Every run's review summary

```
statecraft-cli review list <path> [--json]
```

One chain open, then for each run the fold lists, in `run list`'s order
(the order of each run's first record in the chain), the computation
`review show` performs for that run against that opened chain, reduced to
this row:

```json
{
  "run": "091-provider-qualify",
  "attempt": 1,
  "outcome": "refused",
  "next": "operator",
  "nextReason": "attempt-not-completed",
  "acceptance": "not-recorded",
  "decision": null,
  "delivery": { "state": "none", "pullRequest": null, "url": null, "mergeCommit": null, "openedAt": null, "endedAt": null },
  "attempts": { "count": 1, "bound": 3 }
}
```

- `outcome` is the latest attempt's outcome word from the fold, `null`
  while it has none, so a reader can tell a live attempt's row apart.
- `next`, `nextReason` (present exactly when `next` is `operator`),
  `attempts` and `delivery.state`, `pullRequest`, `url` and `mergeCommit`
  are the values `review show` answers, computed by the same function, not
  a second implementation.
- `acceptance` is `"not-recorded"` or the acceptance in force's `word`,
  `id`, `stale` and `at`; `decision` is `null` or the decision in force's
  `value`, `by` (as `review show` renders it), `id` and `at`.
- `delivery.openedAt` is the `at` of the latest non-intent `pull-request`
  delivery record of the attempt, and `delivery.endedAt` that of the latest
  non-intent `end` record, each `null` where there is none.
- A run the fold lists with no attempt (records filed under a run id that
  never began one) is `{ "run": <id>, "attempt": null, "unanswered":
  "no-attempt" }`; it is never omitted.

The answer is `{ "runs": [ ... ] }`, every run, unpaged. It reads what
`review show` reads (the chain, the committed declaration at each attempt's
base and the candidate's private reference) and nothing remote. Exit 0 with
any rows, including none; `review show`'s exit 1 for "not decided `land`"
has no meaning over a list. `review show` is unchanged.

### 3.4 Attempt times on run list

Each attempt row of `run list --json` gains three members:

| Member | Value |
|---|---|
| `startedAt` | The envelope `timestamp` of the attempt's first `prepare-workspace` intent record. |
| `endedAt` | The envelope `timestamp` of the record that gave the attempt its outcome: its `attempt` outcome record, or the conclusive reconciliation (spec 003 section 3.6.1 rule 4) that made it `interrupted`. `null` while it has none. |
| `endedBy` | `outcome` or `reconciliation`, naming that record's kind; `null` with `endedAt`. |

The value is the string the appending process wrote, verbatim. Every
appender since spec 003 writes RFC 3339 UTC from its clock, and the
timestamp is part of the record's hash, so it is the time as recorded and
tamper-evident, not a verified time. A reconciliation `unknown` leaves the
attempt live and `endedAt` `null`. `run list` stays a fold of the record and
nothing else (spec 006 section 3.9). The human rendering adds the two times
to each attempt's line.

### 3.5 The repository's record after a cursor

```
statecraft-cli record events <path> [--after <position>:<record-hash>] [--limit <n>] [--json]
```

A cursor is a record's zero-based position in the repository's chain and
that record's `record_hash`, written `<position>:<record-hash>`: the chain
position and head hash spec 039 section 3.2 requires. Because the chain's
anchor names the repository key, a cursor taken from another repository's
chain cannot match.

Without `--after` the answer starts at position 0; with it, after that
position. `--limit` is 1 to 10000, default 1000. The answer:

```json
{
  "after": { "position": 41, "recordHash": "<hash>" },
  "events": [
    { "position": 42, "recordHash": "<hash>", "id": "<record id>", "at": "2026-12-05T08:00:03Z", "entry": { "kind": "evidence", "run_id": "106-loop-stop-and-operator", "attempt": 0, "subject": "loop-step", "detail": {} } }
  ],
  "next": { "position": 42, "recordHash": "<hash>" },
  "head": { "position": 57, "recordHash": "<hash>" },
  "more": true,
  "tornTail": null
}
```

- `events` are in chain order and cover every record: every run's, loop
  records filed under no run, halt and repository records. `entry` is the
  payload as `run events` renders it. A record whose payload does not decode
  as an entry is returned with `entry: null` and `undecodable: true`, so the
  cursor never steps over a record unseen.
- `next` is the last record returned, or `after` when none was; `head` is
  the chain's last complete record, `null` for an empty chain; `more` is
  whether records remain past `next`.
- `tornTail` reports a trailing incomplete record (`offset`, `bytes`) as
  spec 003 section 3.8 reports it; it is not a record and has no position.
- Refusals, exit 2: `cursor-mismatch` when the record at the position has
  another hash (the chain is not the one the cursor was taken from),
  naming both hashes; `cursor-ahead` when the position is past the head. A
  cursor that does not parse is usage, exit 3.

`run events` (spec 048) is unchanged. The observation chain of spec 027
(proposals) is a separate chain and is not read here.

### 3.6 Whether a live attempt is still supervised

**The lock.** Every process that appends an attempt's
`prepare-workspace` intent and then supervises the attempt (`run`, `run
--rework`, and spec 048's `attempt.retry` and `attempt.continue`) creates
and takes, blocking and exclusive, the attempt's **supervision lock**

```
<home>/records/<key>.supervision/<run-id>/<attempt>.lock
```

before it appends the intent, and holds it until the attempt's outcome is
durable. Like the repository lock (spec 003 section 3.1.4 rule 7, whose
release rules it follows, an explicit unlock and close-on-exec), the
operating system releases it when the process ends, however it ends. It is
held in addition to the repository lock, never instead of it. No writer
takes it in any other way, so a reader's brief shared hold can delay the
supervisor's blocking take by at most that hold and can never make a writer
refuse. A lock that cannot be created or taken is spec 003's
`LockError::Failed`: the verb fails before the intent, and nothing is
appended. The file is not removed after the attempt; removing it would race
a reader.

**The read.**

```
statecraft-cli run supervision <path> [--json]
```

For each attempt the fold holds live (no outcome and no conclusive
reconciliation), in `run list`'s order, it opens the attempt's lock file
read-only, never creating it, and tries a non-blocking shared lock:

| `supervisor` | Observed |
|---|---|
| `running` | The shared lock would block: a process holds the exclusive lock. |
| `ended` | The shared lock was taken (and released at once): no process supervises the attempt, which has no outcome; `run reconcile` (spec 003 section 3.6.1) is the operator's act. |
| `not-recorded` | No lock file: the attempt began before this spec or under a build without it. Never read as either word above. |
| `unreadable` | The file could not be opened or locked for another reason, with the detail. |

Each row is `{ "run", "attempt", "supervisor", "detail", "reconciliation",
"provider" }`: `reconciliation` the latest `unknown` reconciliation's word
or `null`; `provider` the pid `launched.json` confirmed and whether a
process with that id exists now (`{ "pid", "exists" }`, the observation
spec 003 section 3.6.1 already makes, which identifies nothing), or `null`
where no launch record confirms one. The answer is `{ "attempts": [ ... ]
}`; with no live attempt it is empty, exit 0. Exit 1 when any row is other
than `running`: an attempt nobody is observed to supervise is a state a
person resolves. The read changes no word of the record: `run list` still
shows the attempt live, and `review show`'s `next` is unchanged (spec 106
section 4).

What it does not establish: that the holder is a healthy supervisor, only
that some process holds the lock the supervisor takes; nor anything about
an attempt on another host.

### 3.7 land status for a named repository

```
statecraft-cli land status [<path>] [--repo <owner/name>] [--json]
```

With `<path>`, every read spec 063 section 3.6 makes from the current
directory (the committed declaration at `HEAD`, `spec-spine.toml`, the
`origin` remote `--repo` defaults to, `registry plan`) is made in that
directory, and the operation receives it as its context. Registration is
neither required nor consulted, as for every spec 063 verb. A path that is
not a directory is usage, exit 3. Without `<path>` the answer is byte for
byte what it is today. It still reads GitHub through the operator's `gh`;
an unavailable network is its failure, exit 4, as before.

### 3.8 The amended specs

- **Spec 003**: section 3.1.4 rule 7 gains the supervision lock of
  section 3.6 beside the repository lock; section 3.6 gains the
  observation `run supervision` reports; the attempt fold carries the
  times of section 3.4.
- **Spec 006**: section 3.1 gains `review list`, `record events` and `run
  supervision`; section 3.9's `run list` gains the members of section 3.4
  and still reads nothing else. `run supervision` reads only the product
  home's lock files and launch records, within what section 3.6 there
  says the binary reads (its arguments, the target and the home).
- **Spec 048**: section 3.6's cursor gains a repository-wide form,
  position and record hash, beside the per-run one, which is unchanged.
- **Spec 063**: section 3.6's synopsis gains `[<path>]`.
- **Spec 082**: section 3.11 gains `review list` with exit 0 and 2, its
  row derived from the `review show` account.

No acceptance command of an amended spec is replaced, so no
`amends_verification` is declared.

### 3.9 Acceptance

The implementing change proves, each by a named test over fixture chains
and a fixture repository, with no provider and no network except where
stated:

1. A chain holding a refused attempt (`operator`, `attempt-not-completed`),
   an accepted and judged run, a delivered and merged run, a live attempt
   and a run with no attempt: every `review list` row equals the members of
   `review show` for that run, and the no-attempt row is present.
2. `run list` times equal the envelope timestamps of the named records; a
   live attempt's are `null`; a conclusively reconciled attempt's
   `endedBy` is `reconciliation`.
3. Paging a chain of more than `--limit` records by `next` returns every
   position once, in order, to `head`; a cursor with a changed hash is
   refused `cursor-mismatch`, one past the head `cursor-ahead`; an
   undecodable payload is returned marked.
4. `run supervision` reads `running` while a test process holds the
   attempt's lock, `ended` after that process is killed with no outcome
   appended, `not-recorded` with no lock file; a writing verb run while a
   reader holds the shared lock is not refused.
5. `land status <dir>` from another working directory equals `land status`
   run in `<dir>`, over a recorded `gh` fixture.
6. For every read, the chain file's bytes and the home's file list are the
   same before and after.

## 4. Out of scope

- Serving these reads over HTTP, sessions and change notices (cli draft
  124), and what the Desk shows (cli draft 122).
- A lifecycle census verb (section 3.1).
- Times on `run show`, the run's spec id and admission cause, and reason
  codes for `work list` exclusions, which the dashboard's proposal
  `statecraft-cli-003-run-record-facts` (statecraft-dashboard `d65b43c`)
  also asks for.
- A cursor over the observation chain of spec 027, and a `--since` filter
  on `run list` (the same repository's `statecraft-cli-027-chain-cursor`).
- A follow or watch mode on any read: spec 027 section 4 and spec 001's
  exclusion of a standby daemon stand.
- Changing what any `next` word means, or recording a reconciliation from
  the supervision read.
- Several repositories in one answer, and anything on another host: the
  hub's (platform draft 008).

## 5. Resolved decisions

**2026-12-05: M-1 is dropped, not specified.** spec-spine's registry report
answers it exactly, and spec 039 section 3.2 already names spec-spine's
structured reports as the specification authority beside the run record.
A CLI verb that re-served it would be a second reader of the same report.

**2026-12-05: `review list` reuses the account, and is unpaged.** A row
computed by a second implementation could disagree with `review show`; one
chain open also gives every row the same state, which a fan-out of
`review show` calls does not. A repository's runs are bounded by its
corpus, so no page is needed now; a bound is a later change if one is.

**2026-12-05: the cursor carries the record's hash, not only its
position.** Spec 039 section 3.2 requires it, and a bare position cannot
tell a replaced or foreign chain from the one it was taken in.

**2026-12-05: a dedicated supervision lock, not a probe of the repository
lock.** Every writer takes the repository lock, so its being held does not
say a supervisor runs, and a reader trying it could make a concurrent
writer refuse `lock-busy`. A lock only the supervisor takes, blocking,
answers exactly the question and cannot turn a read into a refusal. It is
per attempt, so it needs no change if parallel lanes (cli draft 120) are
ratified; that draft's lane lock is "held by the supervising process from
the run's first intent until its attempt's outcome is durable", the same
fact, and whichever of the two is built second uses the first's lock rather
than adding a third.

**2026-12-05: `run supervision` is its own verb.** Spec 006 section 3.9
makes `run list` a fold of the record that reads nothing else; an
operating-system observation in it would break that.

**2026-12-05: `land status` takes a path without registration.** No spec
063 verb consults the registration, and the cockpit's repository is
registered anyway.

**2026-12-06 (owner's decision): the cockpit server reads the census.**
Former open item 1, option (a). The lifecycle counts come from
`registry list --json`, the specification authority spec 039 section 3.2
names, read by draft 124's server through spec 029's one resolved judge as
`work list` reads it, and served as a typed operation (draft 124 section
3.6, `registry.list`). `work list --json` is not widened to echo the rows
(option (b)), so spec 003 is not amended and no CLI member is added.

**2026-12-05: the corpus's known contradictions.** Only founding deferral
`F-10` touches this spec: nothing here assumes one live attempt per
repository, and nothing relaxes spec 003 section 3.7.

**2026-12-09 (owner's decision): this spec is ratified before the cockpit
server exists.** Former open item 2, option (a), as recommended. Scripts and a
host's heartbeat (cli draft 121) gain the reads now, and the cockpit server of
cli draft 124 serves them unchanged later.

**2026-12-22 (implementation): `record events` first, and the choices section
3.5 left open.** This change builds section 3.5 only, because cli draft 129's
publisher names a question by the record hash this read answers. Unbuilt:
`review list` (3.3), the times on `run list` (3.4), the supervision lock and
`run supervision` (3.6) and `land status <path>` (3.7), with their edges on
other crates; `implementation` stays `pending`.

- The fold is `record_events` in `crates/statecraft-run/src/operation.rs`,
  beside `run events`' own; the operation and the verb are spec 006's crate's.
- A record hash is written as the chain writes it, `sha256:` and 64 lowercase
  hex digits, so a cursor reads `42:sha256:<hex>`. Any other spelling, a sign
  or a leading zero in the position included, does not parse.
- A repeated flag is usage, as is a limit outside 1 to 10000; usage is
  answered before the registration is resolved.
- A cursor over an empty chain is `cursor-ahead`. A refusal's `details` carry
  `outcome`, `reason`, `detail` and `cursor`, with `found` (the position and
  the hash it holds) for `cursor-mismatch` and `head` for `cursor-ahead`.
- `undecodable` is present only where it is `true`, as section 3.5's example
  row omits it.
- The chain is read with `Chain::read` (spec 094 section 3.4), which creates
  no records directory, and no lock is taken. A read made while a writer is
  appending can therefore report the unfinished line as `tornTail`; the next
  read answers it as a record.
- The human rendering counts the records and names the cursors; the records
  themselves are in the `--json` answer.

**2026-12-23 (implementation): `review list`, the times and `land status
<path>`.** Where the text was silent:

- *A run `review show` refuses*, its candidate reference being unreadable, is
  a row with `attempt`, `outcome` and `unanswered` naming the refusal's
  reason, so one run hides no other.
- *`review show` and `review list`* share one function for where an attempt
  stands. The list reads the declaration of each base once.
- *The human line of `run list`* reads `from <time> to <time>`, `now` for an
  attempt that has not ended.
- *`run list`* opens the chain as this spec's other reads do, creating no
  records directory.

**2026-12-23 (implementation): the supervision lock and `run supervision`.**
Every read of section 3 is built; `implementation` stays `pending` until the
owner's flip. Where the text was silent:

- *Where the lock is taken:* in the one function every attempt begins
  through, once the attempt's number is known and before its first record, so
  no verb can begin an attempt without it. The session that function returns
  holds it, past the conclusion that borrows the session.
- *A run id that cannot name one directory* cannot be locked, so it fails
  there; a read of a recorded one answers `unreadable`.
- *An attempt that begins and is refused* before its intent leaves its lock
  file, which the next attempt of that number takes.
- *Launch records that do not read* give `provider: null`, as absent ones do.

### Open for the owner

| Item | Options | Recommended | Consequence of the recommendation |
|---|---|---|---|
| 1. How does the cockpit get the lifecycle counts M-1 asked for? | Closed by the owner on 2026-12-06 (section 5): option (a), the cockpit server reads `registry list --json` through a typed operation | (a) | Kept as a numbered row so later references stay stable. |
| 2. Ratify this before the cockpit server exists? | Closed by the owner on 2026-12-09 (section 5): option (a), ratified on its own | (a) | Kept as a numbered row so later references stay stable. |

## Verification

Each line is one command. Together they cover every item of section 3.9.

```verify:cli
cargo test -p statecraft-run --locked --test record_events
cargo test -p statecraft-cli --locked --test record_events
cargo test -p statecraft-cli --locked --test review_list
cargo test -p statecraft-cli --locked --test loop_run land_status_of_
cargo test -p statecraft-run --locked --lib a_supervision_lock
cargo test -p statecraft-cli --locked --test run_supervision
```
