---
id: "129-inbox-publisher"
title: "The host worker publishes this repository's records to the hub as \"Needs you\" items and moved lines, idempotently, replayably, and with no session text"
status: approved
implementation: pending
created: "2026-12-05"
summary: >
  Platform draft 011 (attention inbox) names its publisher as missing: the
  part of the host worker that turns this product's records into hub items
  of six kinds and into "moved" lines. This spec is that publisher. It runs
  inside the host-mode worker of cli draft 121, under the hub credential and
  delivery model of platform draft 008, and calls POST /api/hub/items (open,
  resolve, withdraw) and POST /api/hub/moves. It fixes which record raises,
  resolves or withdraws which item, with 011's kinds, keys and subjects;
  derives the open set from the records on every cycle rather than from
  remembered events, so an outage loses nothing and the hub can be rebuilt by
  republishing; sends only identifiers, digests, closed words, times and
  operator names; and states its ordering, bounds and refusals. It amends no
  ratified spec: it adds a duty to draft 121's worker, which is not yet in
  this corpus.
extends:
  # Section 2: the publish cycle, the derivation and the publish ledger.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # Section 2: the two hub calls, in the only crate that speaks HTTP to a cell.
  - { spec: "038-hosted-client", unit: { kind: directory, path: "crates/statecraft-hosted/" }, nature: additive }
  # Section 2: the publisher's members in `host status`.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "038-hosted-client"
  - "048-run-operations"
  - "050-local-halt"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "087-rework-after-failed-delivery"
  - "106-loop-stop-and-operator"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The publisher runs only inside the host-mode worker, as part of its cycle; it reads only through this binary's --json answers, opens no listening socket, invokes no verb that appends a record, and a hub that is unreachable or refuses blocks no local verb."
    anchor: "3-2-where-it-runs"
  - id: "R-2"
    kind: requirement
    text: "Each cycle the publisher derives, per registered project, the set of needs section 3.3's table places from the records as they now stand, compares it with the publish ledger, and sends open for each need the ledger lacks, and resolve or withdraw, citing the record that ended it, for each ledger item the records no longer place; it never closes an item without citing a record or commit, and never infers one from absence."
    anchor: "3-3-what-raises-resolves-and-withdraws-an-item"
  - id: "R-3"
    kind: requirement
    text: "Every item the publisher opens carries 011's kind, key and subject exactly as section 3.3 fixes them, the subject being a record identity with its record hash, the SHA-256 of a spec.md file's bytes at a named commit (file-bytes-sha256), or a release RevisionId; an item whose subject the publisher cannot name by identity and digest is not published."
    anchor: "3-3-what-raises-resolves-and-withdraws-an-item"
  - id: "R-4"
    kind: requirement
    text: "Every publish carries a publish id derived only from its kind, key, action and cited digests, so the same need published twice, from any replay, sends the same id; the ledger advances only after the hub acknowledges, and a lost acknowledgement is answered by sending the same publish again."
    anchor: "3-5-idempotence-outage-and-replay"
  - id: "R-5"
    kind: requirement
    text: "On worker start, on a deleted or unreadable ledger, on a hub store epoch (platform draft 008's storeEpoch) different from the ledger's, and at least every 24 hours, the publisher replays: it republishes every need the records place, every moved line whose source record is within the hub's retention window, and closes, citing a record, every open item the hub holds for this host that the records no longer place."
    anchor: "3-5-idempotence-outage-and-replay"
  - id: "I-1"
    kind: invariant
    text: "No publish carries text a session wrote or an operator typed as a reason or note: only identifiers, digests, counts, times, commit hashes, spec ids, words from closed sets, a bounded tool name and the operator name; a field outside the per-kind allowlist of section 3.4 is never sent, and a value that fails its pattern is replaced by a withheld marker."
    anchor: "3-4-what-leaves-the-host"
  - id: "R-6"
    kind: requirement
    text: "The publisher sends an item's assignee as the operator name the record holds, and never a cell principal it did not receive from the hub; matching a name to a principal is the hub's, by platform draft 009's actor.operator string."
    anchor: "3-6-the-operator-name-and-the-principal"
  - id: "R-7"
    kind: requirement
    text: "Publishes of one repository are sent in chain order, one call in flight per repository, an item's open before its close, closes ahead of new opens when a bound is reached, and each call holds at most 100 entries and 256 KiB."
    anchor: "3-7-ordering-and-bounds"
  - id: "R-8"
    kind: requirement
    text: "The refusals of section 3.8 send nothing for the need refused, are reported by host status with their reason word, and are never retried as a different publish; a hub refusal of an entry is recorded against that entry and not retried until the records change it."
    anchor: "3-8-refusals"
  - id: "V-1"
    kind: verification
    text: "Against a loopback test hub over fixture chains: each record of section 3.3's table opens, resolves or withdraws the item it names with the cited record; republishing after deleting the ledger, after a hub epoch change and after a hub outage sends the same publish ids and leaves the hub's open set equal to the one the records place; a question's input, a finding summary, an operator's reason and an absolute path never appear in any request body; each refusal of section 3.8 sends nothing for its need; a ratify subject is the SHA-256 of the spec.md bytes, and two hosts staging one version publish one host-update key with the release RevisionId as subject."
    anchor: "3-8-refusals"
    inputs:
      - "crates/statecraft-hosted/src/api.rs"
      - "crates/statecraft-cli/src/commands.rs"
---

# 129: The inbox publisher

## 1. Purpose

Platform draft 011 (attention inbox) gives the hub one "Needs you" list of
six kinds, Mine and Team with claims, and a digest of what moved. Its section
3.9 names what it cannot supply: "The publisher in the host worker that turns
records into items", which its reconciled text and platform draft 010
(phone surface, its M-4) now assign to this spec, as cli draft 121 sections
3.5 and 3.11 do.

The canvas rows it serves are the Desk's **"Needs you" inbox across kinds**,
**Mine / Team with "Take it"** (only the assignee half: who an item names)
and **Moved without you, open ends** (only the lines a host publishes). The
screens, claims and the digest itself are draft 011's.

Per owner direction 2026-11-18/19 the hub folds into the platform cell and
uses the cell's identity, execution stays on hosts, and the Mac half belongs
to this repository. The records that say a person is needed are already
here: a held question (spec 080 section 3.4), `review show`'s `next` and
`nextReason` (spec 082 section 3.11, spec 083 section 3.14, spec 087 section
3.8, spec 106 R-1), the `delivery-result` record (spec 087 section 3.2) and
the `loop` record with its stop and operator (spec 083 sections 3.8 and 3.9,
spec 106 R-2 and R-3). Nothing carries them to the hub. Draft 011 decided
that an item needs a record and that the inbox must be rebuildable by
republishing; this spec is what makes that true on the host side.

## 2. Territory

No file is claimed, and no `extends` edge is declared: a draft that carried
them would make the coupling gate refuse every change to those crates until
ratification (spec 102 section 2). The implementation lands where cli draft
121 puts its worker:

- `crates/statecraft-host/` (draft 121's new crate): the publish cycle, the
  derivation of section 3.3 and the publish ledger;
- `crates/statecraft-hosted/` (spec 038): the two hub calls, since that
  crate is the only one that speaks HTTP to a cell;
- `crates/statecraft-cli/` (spec 006): the publisher's members in `host
  status`.

Edges to drafts 121, 125 and to platform drafts 008 and 011 are named in
prose, not declared, because none of them is in this corpus yet (section 5).

## 3. Behavior

### 3.1 Words

- **Need**: a state of the records that section 3.3's table says raises an
  item. A need has a kind, a key and a subject.
- **Publish**: one entry sent to the hub: `open`, `resolve` or `withdraw`
  for an item (draft 011 B-3), or one moved line.
- **Publish ledger**: the publisher's file of what the hub acknowledged:
  per repository, the chain cursor, the open items with their subject
  digests, the last published ready set and lifecycle snapshot with their
  commit, and the hub's store epoch (`storeEpoch`, platform draft 008
  B-7). It lives in the host directory of draft
  121 (`~/.statecraft-host/publish/<origin digest>/<project>.json`, mode
  `0600`). It is a cache: it is never evidence, never authority for a
  record, and deleting it costs one replay (section 3.5).
- **Record hash**: the chain's `record_hash` of a record, as cli draft 125's
  `record events` answers it beside the record's identity and position.

### 3.2 Where it runs

- **R-1.** The publisher is a step of draft 121's worker cycle (section 3.4
  there), run after the heartbeat at the same period (default 15 seconds).
  It adds no process, no lock and no verb. It reads only through this
  binary's `--json` answers, as draft 121 section 3.5 requires of every
  report, parses no record file, and invokes no verb that appends. It
  speaks only to the enrolled origin with draft 121's host credential
  (section 3.3 there) and platform draft 008's bearer model (section 3.2
  there). A hub that is unreachable or refuses changes no local verb and no
  record (this repository's constitution principle XIII; the platform
  constitution's principle XVI, as platform draft 008 section 1 reads it);
  the next cycle derives again.

Halt state does not stop publishing: a halt of any scope (spec 050) stops
work, and reporting that work stopped is what a person needs. A `logged-out`
worker (draft 121 section 3.2 rule 5) publishes nothing.

### 3.3 What raises, resolves and withdraws an item

- **R-2.** Each cycle, per registered project (`project list --json`, spec
  002), the publisher derives the needs the records place now, compares them
  with the ledger, and publishes the difference: `open` for a need the
  ledger lacks, and `resolve` or `withdraw` for a ledger item no longer
  placed, citing the record that ended it. It is level-triggered: new
  records only say which runs to read again; what is open is decided by the
  records as they stand. A need the records place and then unplace between
  two cycles is never published (a question answered within one period
  raises no item).
- **R-3.** Kinds, keys and subjects are draft 011 B-1's, exactly:

| Kind | Opened when | Key (after tenant and repository) | Subject | Resolved elsewhere by | Withdrawn by |
|---|---|---|---|---|---|
| `question` | a `question` record (spec 080 section 3.4) whose state is `open` | run, attempt, `question-NNNNNN` | the `question` record | its `question-answer` record (080 section 3.5); `resolve` as `expired` citing the supervisor's `expired` record (080 section 3.6) | the attempt's outcome record when the attempt ended with the question still open (spec 003 sections 3.3, 3.4) |
| `candidate` | `review show --json` answers `next` `decide`, or `operator` with `nextReason` `mode-operator`, `hold-not-reworkable`, `rework-bound`, `authority-change` or `not-accepted` | run, candidate identity | the acceptance record in force | the `review-decision` record in force once `next` leaves that set (082 section 3.6) | the record that made the candidate not the latest: a new attempt's intent, or a new acceptance for another candidate |
| `ratify` | a row of `work list --json` (spec 003 section 3.1.2) with `status` `draft`, read at a commit under section 3.3 rule 3 | spec id | the `spec.md` file at that commit, by the SHA-256 of its bytes (`file-bytes-sha256`, the digest platform draft 012's `statecraft/ratification/v1` and draft 009's `spec.ratify` bind) | the commit at which the spec's `status` is no longer `draft` | the commit at which the spec is absent |
| `host-update` | draft 121 section 3.8 stages and verifies a newer version; tenant-level, no repository (rule 6) | version | the release `RevisionId` the verified manifest names for that version (draft 121 section 3.8 rule 2), the subject of platform draft 012's `statecraft/host-update-approval/v1` | this host's applied version in draft 121's `updates/last.json`; the hub resolves the item once every host on its list has so reported (011 B-4) | a newer version staged (citing its release revision), or the staged archive refused on re-verification (citing the refusal word) |
| `delivery-failed` | a `delivery-result` record (spec 087 section 3.2) of `failed` or `unreviewed` for the delivered head, with `next` `decide` or `operator` | run, delivered head | the `delivery-result` record | the `review-decision` recorded after the result (087 section 3.3), or the `land record` answer `merged` or `closed` (082 section 3.10) | a later `delivery` record naming another head |
| `loop-stopped` | a `loop` record (spec 083 section 3.9) whose stop is one of these spec 083 section 3.8 stops: `waiting`, `operator-required`, `delivery-failed`, `halted`, `refused` or `failed` (`idle`, `bound`, `not-armed` and `not-configured` are never raised; the last two append no `loop` record, rule 5) | loop invocation | the `loop` record | none | a later invocation's `loop-step` intent or `loop` record naming the same run or spec; the run's `next` reaching `done` or `closed`; for `operator-required`, a record that settles it alone (rule 8); for `halted`, the resume record that lifted the scope (spec 050) |

Rules for the table:

1. A `candidate` or `delivery-failed` need is opened only after it has held
   for the settle window (default 10 seconds, two reads on the host's clock).
   A loop under a `policy` mode (spec 083 section 3.5) answers `decide` for
   the moment between a judge's outcome and its own `decide` step; publishing
   that moment would open and resolve an item nobody could act on. A
   `question` is never delayed: its expiry runs from the record (spec 080
   section 3.6).
2. A `question` item's expiry is the `question` record's time plus the
   run's `questionExpirySeconds` (spec 080 section 3.6). No other kind is
   published with an expiry.
3. `ratify` items and the ready-set and lifecycle lines of section 3.4 are
   read from the project's checkout only when its tracked tree is clean and
   its `HEAD` is the head of its default branch's remote-tracking ref, and
   are published with that commit. The publisher never publishes a commit
   that is an ancestor of the commit it last published for that repository.
   A checkout on another branch, or dirty, publishes neither, and `host
   status` says so; work in progress is not a draft awaiting ratification.
4. A need that falls outside 011's six kinds raises no item, even where a
   person is needed: `next` `operator` with `attempt-not-completed` on a run
   no loop drove. A loop that stops on that reason raises its `loop-stopped`
   item. A `delivery-result` that meets its row raises its item whether or not
   a loop drove the run (section 5, 2026-12-23).
5. A loop stop that appends no `loop` record (spec 083 section 3.9: a
   refusal at admission, which includes `not-armed` and `not-configured`,
   or `idle` or `bound` before any step) raises nothing, as draft 011
   section 5 already says. This is the one stop rule draft 011 and cli
   draft 122 use.
6. A `host-update` item is tenant-level (draft 011 section 3.1): one item
   per version per tenant, keyed by version alone, listed to
   `tenant(owner)`. Each host that stages and verifies the version publishes
   `open` with the same key and subject; the hub adds a host not yet on the
   open item's host list and opens nothing new (011 B-2). That host list is
   what the single draft 009 `host.update` act over `{ release, version,
   hosts }` approves. The publisher sends its own host id with the entry and
   no `repository`. A `withdraw` from one host of several drops only that
   host from the item's list, and the hub withdraws the item when its list
   is empty (draft 011 B-2; the owner's decision of 2026-12-06, section 5).
7. `ratify` and ready-set lines read this binary's `work list --json`,
   which reports the registry's `status` of each spec at the checkout;
   draft 011 names the same source as `spec-spine registry list --json` and
   `registry plan --json`. The publisher does not run spec-spine itself
   (R-1); the item's key and subject are the same either way.
8. An `operator-required` stop's item is withdrawn only on a record that
   settles the stop alone: a new attempt's intent for the run, the stopped
   attempt's first `delivery` record, or the run's `delivery` record of its
   pull request merged or closed. No `--json` answer names the record that
   changed what `review show` answers, and that answer can change with no
   record, so after a manual `review land`, `review hold` or `accept` the
   item stays open until the run next moves.

Moved lines are published to `POST /api/hub/moves`, from the sources draft
011 section 3.6 assigns to a host:

| Line | Built from |
|---|---|
| run landed with no person, or with people | a `loop` record ending `done`, its `humanActs` kinds (spec 083 section 3.9), and the run's `land record` answer `merged` with the merge commit (082 section 3.10) |
| ready set | the ready set of `work list --json` at a commit, under rule 3; the hub derives "became ready" and "stopped being ready" from two successive sets |
| lifecycle | each spec id with its `status` and `implementation` at a commit, under rule 3; the hub derives "ratified" from two successive snapshots |

A snapshot is sent whole and is keyed by repository and commit, so the same
commit publishes the same snapshot. The publisher computes no difference of
its own.

### 3.4 What leaves the host

- **I-1.** Draft 011 B-1 says an item carries no text a session wrote, and
  spec 083 section 3.9 keeps session text out of loop records. The publisher
  goes further and sends only these fields, per entry:

| Field | Value |
|---|---|
| `publishId` | section 3.5 |
| `kind`, `action` | 011's closed words |
| `repository` | the spec 005 repository id when registered with the cell; otherwise the `origin` remote reduced to host, owner and name, with any userinfo, port and query removed; absent for a `host-update` |
| `host` | this host's id (draft 121 section 3.1), on a `host-update` entry |
| `version` | a `host-update`'s version, as the verified manifest names it |
| `spec`, `run`, `attempt`, `candidate`, `question`, `invocation` | identifiers as the record holds them |
| `subject`, `cited` | identity and record hash, or commit, or digest |
| `detail` | closed words only: `next`, `nextReason`, the stop word and reason, `result`, the acceptance word, `humanActs` kinds, counts of findings by class |
| `toolName` | a question's tool name, at most 64 bytes matching `[A-Za-z0-9_.:-]+`, else `withheld` |
| `inputDigest` | a question's input digest (spec 080 section 3.4) |
| `assigneeName` | section 3.6 |
| `recordedAt`, `expiresAt` | the source record's time; a question's expiry |
| `commit`, `pullRequest`, `mergeCommit` | hashes and a number |

Never sent: a question's held input; a finding's summary, path or line; an
operator's reason or note (spec 080 section 3.5, spec 082 section 3.6); a
branch name; a pull request title or URL; a check run's name; an absolute
or relative filesystem path; any token or credential; anything read from a
session's stream. A value that fails its field's pattern is replaced by
`withheld`, never truncated into the request.

### 3.5 Idempotence, outage and replay

- **R-4.** A `publishId` is the sha256 of the canonical bytes of the entry's
  kind, key, action, subject digest and cited digest or commit, and for a
  `host-update` also the host id, so a second host's `open` of the same
  version is a distinct publish the hub joins (rule 6). It contains
  no time and no counter, so the same need published from any cycle, any
  replay or any host restart has the same id. Draft 011 B-2 already makes a
  repeated `open` with the same digest change nothing; the publisher relies
  on that and on the hub answering a repeated `resolve` or `withdraw` of a
  closed item as already closed, which the publisher reads as acknowledged.
  A moved line's id covers the cited record or the repository and commit.
- The ledger advances only after the hub acknowledges an entry. A call whose
  answer is lost (timeout, connection reset) is sent again unchanged at the
  next cycle. A publish is never dropped to make progress: a call that keeps
  failing backs off (draft 121 section 3.4 rule 6, capped at 300 seconds)
  and holds its repository's later publishes behind it (section 3.7).
- **Outage.** Nothing is queued while the hub is unreachable: when it
  returns, the next cycle derives the needs as they then stand and sends
  the difference against the ledger. A question opened and answered during
  the outage raises no item; a candidate that moved twice opens once, with
  its latest subject. Moved lines are not lost, because they are derived
  from records the chain keeps; a line is sent with its `recordedAt`, and
  draft 011 places it (section 5, 2026-12-23).
- **R-5. Replay.** The publisher replays on worker start, when the ledger is
  absent or unreadable, when the heartbeat acknowledgement's `storeEpoch`
  (platform draft 008 B-7) differs from the ledger's, and at least every 24
  hours. A replay:
  1. reads every run whose `next` is not `done` or `closed` (cli draft
     125's `review list`, or `run list` and `review show` per run before it
     lands), every live attempt's open question, and the latest `loop`
     record per invocation, and publishes every need they place;
  2. republishes the moved lines whose source record is younger than the
     hub's retention of resolved items (30 days, draft 011 section 3.3) and
     the current ready-set and lifecycle snapshots;
  3. reads the open items the hub holds as published by this host, through
     `GET /api/hub/items/published?state=open&host=<hostId>` (platform
     draft 011 B-13, every page by its cursor), and
     closes each one the records no longer place, citing the record that
     ended it. One whose ending the records cannot show (an unregistered
     project, a chain that no longer verifies) is left open and reported
     `unexplained` in `host status`; the publisher, like the hub (011 B-5),
     closes nothing by inference.

Because every item and every line is derived from a record, a hub that lost
its store (draft 008 B-14 makes hub rows rebuildable from nothing) is
rebuilt by the replays of the hosts that published into it. Claims and
watermarks are not rebuilt: they are hub state, not host records.

### 3.6 The operator name and the principal

- **R-6.** CLI records name operators by a free name, recorded as supplied
  and not authenticated (spec 002 section 3.35, spec 003 section 3.1.4;
  spec 080 section 3.5; spec 083 section 3.9). The publisher
  sends the assignee draft 011 section 3.4 asks for, as `assigneeName`:

| Kind | `assigneeName` |
|---|---|
| `question` | the operator of the attempt's run (`run show --json`) |
| `candidate`, `delivery-failed` | the operator of the latest loop invocation that stepped on the run (spec 106 R-2, R-3), else the run's operator |
| `loop-stopped` | the invocation's operator (spec 106 R-3); none for an invocation whose records hold none (106 I-1) |
| `ratify`, `host-update` | none |

The publisher never sends a cell `sub` or principal it did not receive from
the hub, and never guesses one from a name. Matching a name to a principal
is the hub's: platform draft 009 defines the operator string `actor.operator`
(the Rahi session's email, verbatim), draft 011 section 3.4 makes an item
"Mine" when its operator name equals that string for the caller, and draft
008 takes no binding. A relayed act's operator is that string (draft 121
section 3.6 rule 1), so a name written by a relayed act matches with no
table. A name that matches no principal of the tenant assigns none, and the
item reaches a person through Team or a claim.

### 3.7 Ordering and bounds

- **R-7.** Within one repository, publishes are sent in the chain order of
  the records they cite, with one call in flight; an item's `open` is always
  acknowledged before its `resolve` or `withdraw` is sent. A publish the hub
  has not acknowledged holds every later publish of that repository. Across
  repositories there is no order, and one stuck repository holds no other.
  Within one cycle, closes are sent before opens.

| Bound | Value | On reaching it |
|---|---|---|
| Entries per call | 100 | the rest go in the next call |
| Request body | 256 KiB, as draft 008's heartbeat | the call is split |
| Open items tracked per host | 1000 | new opens wait; closes and moved lines still go; `host status` reports `bound-reached` |
| Moved lines per replay per repository | 2000 | oldest beyond the bound are not republished, and `host status` reports how many |
| Snapshot entries | 1000 specs | the snapshot is refused `snapshot-too-large` and not sent |
| Hub `429` or `5xx` | backoff, capped at 300 seconds | the repository's later publishes wait |

### 3.8 Refusals

- **R-8.** Each of these sends nothing for the need concerned and is shown
  by `host status --json` with its word, the project, and the record or
  commit it concerns:

| Case | Word |
|---|---|
| The subject cannot be named by identity and record hash, commit or digest | `no-subject` |
| A field fails its pattern and is required (not merely withheld) | `unpublishable-field` |
| The project has no `origin` remote and no repository id | `no-repository` |
| A chain cursor the read refuses `cursor-mismatch` (cli draft 125) | `chain-mismatch`; the repository is not published again until a replay succeeds |
| A checkout that is dirty or off its default branch's head, for `ratify` and snapshots | `checkout-not-at-head` |
| A commit older than the one last published for the repository | `commit-regressed` |
| A snapshot over its bound | `snapshot-too-large` |
| No credential, or the hub answers `401` | `logged-out`; the worker stops as draft 121 says |
| The hub answers `404` for the host (draft 008 B-5, B-6) | `host-not-registered`; nothing more is sent until a heartbeat registers it |
| The hub refuses one entry `422` | recorded against that entry's `publishId`, not retried until the records change the need |

`host status --json` (draft 121 section 3.2 rule 6) gains a `publisher`
member: per project, the cursor, the open item count, the unacknowledged
count, the last replay time and the refusals above. It still sends no
request.

### 3.9 Surfaces that exist

| Surface | Where |
|---|---|
| `question`, `question-answer`, `expired` records; `run show --json` reports an open question | spec 080 sections 3.4 to 3.6; spec 048 section 3.6 |
| `review show <path> <run-id> --json`: `next`, `nextReason`, `acceptance`, `decision`, `delivery` | spec 082 section 3.11; spec 083 section 3.14; spec 087 sections 3.3, 3.8; spec 106 R-1 |
| `delivery-result` record; `land record` answer | spec 087 section 3.2; spec 082 section 3.10 |
| `loop show <path> --json`; `loop` and `loop-step` records with operator and `humanActs` | spec 083 sections 3.8, 3.9; spec 106 R-2, R-3 |
| `run list --json`, `run show --json`, `run events` with a per-run cursor | specs 003, 048 |
| `work list --json`, the ready set with each row's `status` | spec 003 section 3.1.2; spec 006 |
| `project list --json` | spec 002 |
| Halt and resume records | spec 050 |

### 3.10 Surfaces that do not exist

| Missing surface | Owner |
|---|---|
| The host worker, its cycle, host directory and `host status` | cli draft 121 |
| `record events` (chain after a cursor, with record hash), `review list` | cli draft 125 |
| `POST /api/hub/items`, `POST /api/hub/moves`, and their entry shape; this spec's section 3.4 is the publisher's proposal and yields to 011 where they differ | platform draft 011 |
| A hub answer to a repeated close of a closed item as already closed, and de-duplication of moved lines by `publishId` | platform draft 011 |
| A read of the open items the hub holds as published by one host (replay step 3): `GET /api/hub/items/published?state=open&host=<hostId>` | platform draft 011 B-13 |
| A hub store epoch, `storeEpoch`, returned on the heartbeat acknowledgement | platform draft 008 B-7 |
| The operator string a principal is known by in CLI records, `actor.operator` | platform draft 009 section 3.1 (draft 011 section 3.4 matches by it) |
| A `--json` answer naming a checkout's head commit, its branch, its default branch's remote-tracking head and whether its tracked tree is clean | spec 002's `project` verbs, by a later cli spec |
| The draft specs `work list` does not list (a draft whose `implementation` is `deferred` is not ready) | spec 003, by a later cli spec |

## 4. Out of scope

- The hub's store, routes, claims, digest and watermark (platform drafts 008
  and 011), and rendering or push (platform draft 010).
- Any act on an item, its signature, and executing it on the host (platform
  draft 009, cli draft 121 section 3.6).
- Submitting records as platform evidence (cli draft 123). A published item
  is coordination, never evidence (draft 011 B-12).
- Answering a held question from the hub (spec 080 section 4, F-01).
- Kinds outside 011's six, ranking and notification policy.
- Any change to what a record holds or what `review show` answers.
- Memory and aicortex (`I-08`, `F-08`).

## 5. Resolved decisions

**2026-12-05: level-triggered, not an event relay.** Forwarding record
appends as events would need an outbox that survives an outage and would
replay states that no longer hold. Deriving the open set each cycle from the
records needs no queue, makes an outage cost nothing but latency, and makes
replay the same code path as a normal cycle.

**2026-12-05: the ledger is a cache in the host directory.** It is not a
record of this product: losing it costs a replay, and draft 121 puts host
state there and records in the product home.

**2026-12-05: a settle window for `candidate` and `delivery-failed`.** A
policy-mode loop passes through `decide` in seconds; an item that opens and
closes before anyone could see it is noise in Team and in the digest. Ten
seconds, not questions, because a question's expiry is already running.

**2026-12-05: repository-wide items only from the default branch's head.**
Two hosts on different branches would otherwise supersede each other's
`ratify` items with each edit. Cross-host order at one commit is section 6
item 2.

**2026-12-05: operator reasons stay on the host.** Spec 082 section 3.10
keeps them out of the pull request body for the same reason: typed text is
not a closed word. A person reads the reason at the desk.

**2026-12-05: reconciled with the other screen drafts.** A `ratify`
subject is the `file-bytes-sha256` digest of `spec.md` (platform drafts 009,
011, 012), not a Git blob. A `host-update` is one tenant-level item per
version keyed by version, subject the release `RevisionId` (platform drafts
011, 012), joined by each host that stages it. `loop-stopped` follows the
one stop rule of draft 011 and cli draft 122. The assignee name is matched
by platform draft 009's `actor.operator`; draft 008 takes no binding.

**2026-12-06 (owner's decision): one host's withdraw of a shared
`host-update` item drops that host.** Former section 6 item 5, option A.
One host's refusal or newer staged version says nothing about another
host's staged archive, so the hub removes that host from the item's list
and withdraws the item only when the list is empty (draft 011 B-2). The
publisher sends the same `withdraw` entry, with its own host id, whatever
the hub does with it.

**2026-12-09 (owner's decision): two hosts publishing one repository.** Former
section 6 item 2. The owner took the recommendation: platform draft 011 is to
keep, per repository, the host whose snapshot it holds, and take another
host's only when the first has been silent past the silence window (011 B-11);
until then the second host's repository-wide publishes are answered as not
taken, and its run items are unaffected. The rule is the platform draft's to
state; nothing in this spec's behaviour changes.

**2026-12-09 (owner's decision): needs platform draft 011 does not name.**
Former section 6 item 3. The owner took the recommendation to widen `candidate`
in 011. **2026-12-23 (owner's decision)** replaces it: "attempt-not-completed:
seventh kind", the platform's side first, and "129 rule 4: drop the two
reasons", `delivery-failed` and `delivery-unreviewed`.

**2026-12-09 (owner's decision): the worker publishes while a halt stands.**
Former section 6 item 4. The owner took the recommendation: as this spec has
it. A halted host that goes quiet is the case open ends exists for.

**2026-12-22 (implementation): the items call.** The wire is platform spec
011's, to which section 3.10 yields: one entry a call, 64 KiB, `source`,
`detail`, `assignee`, `expires` in milliseconds. It refuses an unnamed member,
so `publishId` is not sent but kept in the ledger. An entry that breaks the
hub's patterns is refused before it is sent.

**2026-12-22 (implementation): the question items.** Built: that row.

- *An open at or past its expiry*, by the host's clock, is not sent and not
  owed: the hub would close it at once and keep another row for every replay.
  An item already open is still closed only by a record.
- *An expiry* is any `question-state` record of `expired`, one written because
  the attempt ended included: the record's word is the item's. The withdrawal
  is for a question still open when a record gave its attempt an outcome, a
  conclusive reconciliation included, and cites that record.
- *A repository with no repository id* publishes nothing, `no-repository`: no
  `--json` answer names the `origin` remote section 3.4 falls back to.
- *The whole record is folded* when a record follows the cursor; the cursor
  is only probed otherwise. The worker's reader does not pass on a refusal's
  word, so the mismatch is found by comparing the hash at the cursor's
  position; a chain shorter than the cursor is one too.
- *The ledger's `<project>`* is the digest of the stored root, since two
  projects can share a directory name. A `pending` entry is written before it
  is sent and kept only while the hub may have taken it: a lost answer or a
  `5xx`, not a refused connection, a `429` or a refusal.
- *A record that does not decode* ends nothing and is named; the cursor passes
  it, and the replay of a newer build's start reads it again.
- *At the open-item bound* the ledger keeps no cursor, so waiting opens are
  derived again each cycle.

**2026-12-22 (implementation): the read of the hub's open items.** 50 pages
at most, a page taken whole or not at all.

- *Replay step 3* reads the list before the replay's entries are sent, since
  closes go first. An open question of this repository that the ledger lacks
  is taken into it, so a record that ended it closes it. One no record
  explains is `unexplained`, under its record's hash, as the hub gives no id.
  A read that fails holds the replay; one that is not B-13's page is
  `published-unreadable`, a list past the bound `published-incomplete`, and
  the opens still go.
- *A `404` to a publish* is settled by the same read, which checks the host
  alone: `404` there is `host-not-registered`; an answer means the repository
  is not held, `repository-not-held`, and it alone waits, by the backoff.
- *An unregistered project* is named from the hub's list, not from its
  ledger: a cycle that read the list reports the open questions of
  repositories no registered project or ledger of one names, left open.
- *A repository two projects name* gives `repository-shared` for the items
  one project's records do not explain, since the other's may.

**2026-12-22 (implementation): the worker's step and `host status`.**

- *The step runs* after a heartbeat the hub acknowledged and that heartbeat's
  deliveries, which it must not hold up. A failed heartbeat gives no
  `storeEpoch` and no step. A failed step stops nothing but for a `401`.
- *Its time* is the period's: the wait after it is shorter by what it took. No
  request starts once it has run for a period, and each ends within 10
  seconds, so no more than that and the step's own reads delay a heartbeat. A
  replay that needs longer keeps its progress in the ledger and goes on in the
  next cycle, `period-used`.
- *A requested stop* (spec 176) abandons the call on the wire and starts no
  other. An answer that still arrives is not kept: the entry stands in the
  ledger as `pending`, and the next worker sends it again first.
- *`host status`* reads `publish/<origin digest>/report.json`, which the worker
  replaces after each step: `at`, `stopped` (a word for a step that ended
  early, or for a project list it could not read), `projects` and
  `unregistered`. It is `none` before a step has run and for a host not
  enrolled. What a step did not learn stands as last known. A record that does
  not decode is a refusal, `undecodable`.

**2026-12-22 (implementation): `delivery-failed` items.**

- *The window* is kept in the ledger, `settling`: the time a need was first
  read placed. A later cycle opens it. A restart keeps the time; a lost
  ledger or a clock set back starts it again.
- *`review show`* is asked only of a run whose failed or unreviewed result no
  record has closed and no open item holds, the latest first, for at most half
  of the time a step has left, so that a question still goes.
- *Rule 4 is the exception to the row* until 011 has the seventh kind: on a
  run no `loop-step` record names, its reason raises no item, and `host status`
  names the result's record as `no-item-kind`, owed to nobody. (2026-12-23:
  one reason, not four; spec 109 withdrew `attempt-unresolved`.)
- *Closers*: the decision that names the result (087 section 3.3), and the
  pull request's record that names a new head. A new attempt nobody decided
  on closes nothing: the item stands until one of the row's records.

**2026-12-23 (owner's decision): when a `loop-stopped` item closes.** "129:
both approved". A later stop on the same run or spec withdraws the earlier
item: a repeated `loop run` on a waiting run writes a new `loop` record and no
`loop-step` naming the run, so without this each repeat left one more item
open. `operator-required` closes by rule 8 alone. `review show` naming the
record its answer rests on is left to a later spec. Three entries that
recorded this spec's undeclared edges and its `deferred` state are removed as
superseded; Git keeps them.

**2026-12-23 (implementation): `loop-stopped` items.** Built: that row and
rule 8. Where the row is silent, the item stays open:

- *A later invocation* has no record before the stop. Two that overlap close
  neither's item by this rule.
- *`done` or `closed`* is the `delivery` record of the pull request's end, on
  the run's latest attempt, the one `review show` answers for. Rule 8 takes
  that record from any attempt.
- *The resume* is the first record after the stop that lifts the scope the
  stop names; one written before the `loop` record closes nothing.
- *A reason of two parts*, as a refused verb's, is sent as `withheld`.
- *`bound-reached`* in `host status --json` carries `waiting`, the count.
- *`recordedAt`* is the `loop` record's time, or left out. A hub that does not
  know it answers `422` naming it; the item is sent once more, undated.

**2026-12-23 (implementation): `candidate` items.** Built: that row, with rule
1's window and the reads of `review show` that `delivery-failed` makes, the two
sharing one half of the step's time. Where the row is silent:

- *A failed delivery nobody decided on* can answer `decide` too. It is one
  need, and the `delivery-failed` item's alone. The hold that closes that item
  can leave `rework-bound` or `hold-not-reworkable`: the candidate's.
- *`next` leaving the row with no decision in force*, as when the candidate's
  reference moved, names no record, so the item stays open.
- *A pull request's end* leaves the hold in force, which closes the item.
- *The same candidate accepted again* moves the item's subject once the new
  acceptance has settled; until then the item stands on the earlier one.
- *An answer naming another acceptance or decision* opens and closes nothing;
  *an acceptance naming no candidate* has no key, `unpublishable-field`.

**2026-12-23 (implementation): the line of a run that landed.** Unbuilt still:
`ratify` items and the two snapshots, which wait on section 3.10's last two
rows, and `host-update`; `implementation` stays `pending`. Three entries this
build or a later one supersedes are removed; Git keeps them.

- *The wire* is platform 011's: one line a call, with no publish id and no
  time. The hub keeps a line once for its run and `loop` record.
- *`land`* cites the `delivery` record of the merge; without one the line is
  `no-subject`. `humanActs` names each kind once; a record without it says
  nothing of who acted, `unpublishable-field`.
- *Lines go after the items*, oldest first. The ledger keeps the last one
  answered, and a replay forgets it. Only a replay leaves out a line past the
  hub's retention; past its bound `host status` says `moves-not-republished`
  with the count, until the next.

## 6. Open for the owner

1. **Binding operator names to principals.** Settled by citation: platform
   draft 009's `actor.operator` string, matched by draft 011 section 3.4
   (section 3.6). Kept as a numbered entry so later references stay stable.
2. **Two hosts publishing one repository.** Closed by the owner on 2026-12-09
   (section 5): the recommendation is taken and is platform draft 011's to
   state. Kept as a numbered entry so later references stay stable.
3. **Needs 011 does not name.** Closed by the owner on 2026-12-09 and
   2026-12-23 (section 5): the seventh kind is platform 011's to state. Kept as a
   numbered entry so later references stay stable.
4. **Publishing while a halt stands.** Closed by the owner on 2026-12-09
   (section 5): the worker publishes while a halt stands. Kept as a numbered
   entry so later references stay stable.
5. **One host's close of a shared `host-update` item.** Closed by the
   owner on 2026-12-06 (section 5): option A, the hub drops that host and
   withdraws the item when its list is empty. Kept as a numbered entry so
   later references stay stable.

## Verification

Each line is one command. They cover the `question` items; each later part
adds its own when it is built, so passing them is not this spec's whole
acceptance.

```verify:cli
cargo test -p statecraft-hosted --locked --test items
cargo test -p statecraft-hosted --locked --test moves
cargo test -p statecraft-host --locked --test publish
cargo test -p statecraft-host --locked --test publish_cycle
cargo test -p statecraft-cli --locked --test publish_questions
cargo test -p statecraft-cli --locked --test host_login host_status
```
