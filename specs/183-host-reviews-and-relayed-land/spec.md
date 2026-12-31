---
id: "183-host-reviews-and-relayed-land"
title: "A host reports each review that waits for a person, and executes a relayed land only for the exact head, acceptance and decision the person was shown, and only over a clear review"
status: approved
implementation: complete
created: "2026-12-22"
summary: >
  Amends specs 082, 121 and 126. The phone's judgement card needs what review
  show answers, and no surface carries it to the cell. The host-state type
  gains a reviews member, in closed words, counts, ids and digests. review
  show gains the tamper answer, and run list each attempt's start time.
  review land gains two expected-state operands, the candidate's head and a
  digest over the verdicts. A relayed land needs both and a passkey, and the
  host refuses one while a finding is listed, a check is missing or the tamper
  answer is not clean. A verdict that arrives later refuses the land. Binding
  the verdicts replaces an earlier owner decision of spec 126, by the owner's
  word. Ratify and dispatch are unchanged
  and stay off the phone.
amends:
  - "126-expected-state-operands"
  - "082-judges-and-decision"
  - "121-host-mode-and-hub-login"
extends:
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  # The shared vector of the act, beside the other shared vectors.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
depends_on:
  - "082-judges-and-decision"
  - "121-host-mode-and-hub-login"
  - "126-expected-state-operands"
  - "129-inbox-publisher"
obligations:
  - id: "R-1"
    kind: requirement
    text: "review show --json answers tamper, one of clean, found or unchecked, and verdictsDigest, the digest of section 3.1 over the latest attempt's verdict records and their standing, or none when it has no verdict record."
    anchor: "3-1-what-review-show-gains"
  - id: "R-2"
    kind: requirement
    text: "review land takes --expect-head and --expect-verdicts, each compared under the lock before any other refusal, in the order attempt, head, acceptance, verdicts, decision; a mismatch refuses stale-head or stale-verdicts and appends nothing."
    anchor: "3-2-two-operands-on-review-land"
  - id: "R-3"
    kind: requirement
    text: "statecraft-cli/host-state/v1 gains reviews: one entry per run read whose review show answers next decide or operator, at most 20 reviews read per heartbeat, latest attempt first, each read for that heartbeat and never filled from an earlier one. It is at most 64 KiB in all, kept so by sending findings, then checks, as absent too-many, and then by leaving out whole entries, never by a shorter list."
    anchor: "3-3-what-the-host-reports"
  - id: "R-4"
    kind: requirement
    text: "A relayed land is executed only when its act carries attempt, head, acceptance digest, verdicts digest and decision in force, all five passed as operands and the verdicts digest not none, and its record verifies at assurance passkey."
    anchor: "3-4-the-relayed-land"
  - id: "R-5"
    kind: requirement
    text: "Before it invokes a relayed land the host reads the run's review show and refuses review-not-clear, invoking nothing, when a finding is listed, a check is missing, no check beside acceptance is listed, tamper is not clean, or the review cannot be read."
    anchor: "3-4-the-relayed-land"
  - id: "I-1"
    kind: invariant
    text: "reviews carries no finding summary, path or line, no judge's text, no operator's reason, no branch name and no pull request title or address."
    anchor: "3-3-what-the-host-reports"
  - id: "I-2"
    kind: invariant
    text: "A relayed land records a decision and nothing else: it starts no run, opens, updates or merges no pull request, and ratifies nothing."
    anchor: "3-5-what-a-relayed-land-never-does"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.6's table gives the result that row names, against the built binary."
    anchor: "3-6-scenarios"
    inputs:
      - "specs/082-judges-and-decision/spec.md"
      - "specs/126-expected-state-operands/spec.md"
---

# 183: The host reports reviews and executes a relayed land

## 1. Purpose

Platform spec 010 offers Land and Hold on a judgement card. The card needs the
members of `review show --json`, and nothing carries them to the cell (010 M-4
and its section 5, 2026-12-07), so the cell offers neither act. Platform spec 009 M-5 already names
`hostState` as the place.

A gap has to be closed first. `review land` lists every finding as `waived` and every
verdict as considered, as they stand when the verb runs. Spec 126's operands
bind the attempt, the acceptance and the decision in force, and none of them
moves when a judge returns a verdict. So a person who saw "no findings" can
have a later `high` finding waived under their name. Sections 3.1, 3.2 and 3.4
close it by binding the verdicts, which replaces the owner's "not now" of
2026-12-09 (spec 126 section 5) by the owner's decision of 2026-12-23.

## 2. Territory

`crates/statecraft-host/` (the host state in `src/state.rs`, the relay in
`src/relay.rs`), `crates/statecraft-cli/src/decision.rs`, `run list` in the same
crate, and `crates/statecraft-cli/src/main.rs`, whose `review_verb` parses the
operands and holds the usage text of `review land`. No new unit is claimed. The
implementing change declares the `extends` edges, as spec 126 section 2 has a
draft do.

## 3. Behavior

### 3.1 What `review show` gains

| Member | Value |
|---|---|
| `tamper` | `clean`, `found` or `unchecked`: the answer `review decide` already gives its policy (`statecraft_run::review::tamper`). Today `review show` does not say it. |
| `verdictsDigest` | SHA-256 as bare lowercase hex over one line per verdict record of the latest attempt, in record order: the record's digest as `review show` answers it, one space, its standing (`counted`, `holds` or `superseded`), a newline. `"none"` when the attempt has no verdict record. |

The standing is in the digest because a new acceptance changes which verdicts
count without adding one.

`run list --json` gains the start time of each attempt, which section 3.3 rule
3 orders by. Adding members is compatible (spec 006 section 3.4).

### 3.2 Two operands on `review land`

| Operand | Compared with | Mismatch |
|---|---|---|
| `--expect-head <commit>` | `review show --json` `candidate.branchHead` | `stale-head` |
| `--expect-verdicts <digest\|none>` | `review show --json` `verdictsDigest` | `stale-verdicts` |

Each follows spec 126 sections 3.1 and 3.2: an exact string, at most once,
compared under the lock, exit 2 with error kind `stale`, nothing appended. The
order becomes attempt, head, acceptance, verdicts, decision. The refusal carries
`expected` and `current`. `none` is not a value of `--expect-head`: where
`branchHead` is `null`, or `candidate` is, the comparison fails.

The candidate reference is created once per attempt and never moved (spec 084
sections 3.4 and 3.7). So `--expect-head` fires only when that reference is gone,
when the signed head was never this candidate's, or on an attempt that
recorded no candidate. A changed workspace is the verb's `candidate-moved`, and
a reference that cannot be read its `candidate-unreadable`, before any
comparison.

Verdicts are recorded under the same repository lock, so none can arrive
between the comparison and the decision.

Without the operands the verb is unchanged. `review hold` takes neither: a
hold only withdraws.

### 3.3 What the host reports

`hostState` gains `reviews`, a list. An entry exists for each run read (rule 3)
whose `review show` answers `next` `decide` or `operator`:

| Member | From `review show --json` |
|---|---|
| `project`, `run`, `attempt` | the project's name; `run`; `attempt` |
| `next`, `nextReason` | as answered; `nextReason` (spec 083 section 3.14) omitted when absent there |
| `acceptance` | `{ id, digest, word, stale }`, or `"none"` where it reads `not-recorded` |
| `candidate` | `{ identity, tree, head }`, `head` being `branchHead`, or `"none"` where it is `null` |
| `checks` | per `reviewList` entry: `name` and `state` |
| `findings` | per finding of a verdict whose standing is `counted` or `holds`: the finding's `id` and `severity`, and its verdict's `check` |
| `tamper`, `verdictsDigest` | section 3.1 |
| `authorityPaths` | how many paths the acceptance's `authorityPaths` names, a number (section 5) |
| `decision` | `{ digest, value, by }`, or `"none"` where it is `null`. `by` is `{ "kind": "operator", "name" }`, the name sent only when it is 1 to 254 bytes of printable ASCII and else as `withheld`, or `{ "kind": "policy" }` |
| `delivery` | the `delivery.state` word |

Every digest here is bare lowercase hex with no `sha256:` prefix, as `review
show` already answers record digests.

1. A member the answer lacks is `{ "absent": "<reason>" }`. It is never
   guessed.
2. If `run list` cannot be read for one project, `reviews` is absent as a
   whole, as the worker already does for `questions`. If `review show` cannot
   be read for one run, that run gets an entry with `project`, `run`,
   `attempt` and `next` as `{ "absent": "<reason>" }`, and the rest are sent.
   Such an entry names no candidate, so it matches no card.
3. At most 20 reviews are read per heartbeat: the runs whose latest attempt
   started last. A run that is not listed is unknown to the reader, never
   settled. An entry with more than 200 findings sends `findings` as
   `{ "absent": "too-many" }`. While `reviews` is over 64 KiB as sent, the
   worker takes these steps in order, and stops as soon as it fits:
   - `findings` becomes `{ "absent": "too-many" }`, in the largest entry
     first, then the next, until no entry carries a list of them;
   - `checks` becomes the same, in the same order;
   - whole entries are left out, the last in the order above first. No entry
     at all is within 64 KiB, so this ends.

   Neither list is ever sent shortened. An entry whose `checks` or `findings`
   are absent, for any reason, offers no Land: the reader cannot tell a clear
   review from one it was not shown. Nor does a run with no entry. The desk
   can land it, and section 3.4 rule 3 judges a relayed land by its own read,
   never by what was sent. The hub refuses a whole heartbeat
   whose `hostState` passes 128 KiB (platform spec 008 section 3.3). The cost
   of up to 20 `review show` reads in each heartbeat, every 15 seconds by
   default, is unmeasured. The implementing change must measure it and report
   the figure.
4. A check name outside `[A-Za-z0-9_.:-]{1,64}` is sent as `withheld`.
5. Nothing in I-1's list is sent. Spec 129 section 3.4 keeps the same things
   out of an inbox item; its list binds the publisher, and I-1 states it for
   this member. A finding's `id` is a digest over its path, line and summary
   (spec 068 section 3.2): it carries no text, but someone who can guess all
   three can confirm the guess.

The inbox item stays spec 129's `candidate`. This member supplies the detail
of its card and raises nothing on its own.

### 3.4 The relayed land

Spec 121 section 3.6's Land row becomes:

`review land <path> <run-id> <operator> <reason> --expect-attempt <n>
--expect-head <commit> --expect-acceptance <d> --expect-verdicts <digest>
--expect-decision <d>`

1. All five are read from the act's own subject: `attempt`, `head`,
   `acceptance_digest`, `verdicts`, `decision_in_force`. The unsigned `expect`
   member of the relayed body never supplies or replaces one of them for a
   land. One missing is refused `expectation-missing`; nothing is invoked. `verdicts` of
   `"none"` is refused `verdict-required`, nothing invoked: the person was
   shown no verdict.
2. The record must verify at assurance `passkey`. At `idp` it is refused
   `assurance-insufficient` (spec 121 section 3.6 rule 4 provides the word).
3. **The host looks for itself.** Just before it invokes the verb, the worker
   reads the run's `review show` and refuses `review-not-clear` when a finding
   is listed (section 3.3's `findings`, whatever their number), a check is
   `missing`, no check beside `acceptance` is listed (no judge has read the
   candidate), or `tamper` is not `clean`. A review it cannot
   read is not clear.
   A land typed at a desk is not judged by this rule. The rule comes before
   the verb's own comparisons, so where a record moved and a check is owed
   again, the answer is `review-not-clear` and not the verb's word.
4. Everything else is spec 121 section 3.6's: the pinned root, the act id
   judged once, the operator, the project, the verb's refusal passed back.
5. `reviews`, `verdictsDigest`, both operands and rules 1 to 3 ship in one
   release. The cell offers Land only on an entry that carries
   `verdictsDigest` as a digest, which is the host's promise that it compares
   the head and the verdicts.

The worker already passes spec 126's three operands (spec 121 section 5,
2026-12-22). For a land it still takes one the act lacks from the relayed
body, which rule 1 ends.

**Why both rule 3 and the operand.** A finding recorded between rule 3's read
and the verb's own moves the verdicts digest, so the verb refuses
`stale-verdicts` and waives nothing. Rule 3 alone would leave that window open.
The operand alone would land over a finding the card failed to show, since the
digest signs the verdicts and does not say they are clear.

### 3.5 What a relayed land never does

It records `land` and stops. It never opens, updates or merges a pull request:
`land open` stays a separate verb that no relayed act invokes. It never
ratifies, never starts a run or a loop, and never lands what acceptance did
not accept. A relayed `run.decide` with any decision but `land` is refused
`unknown-act`, as today.

### 3.6 Scenarios

| Given | Then |
|---|---|
| The person sees no findings; a judge then records a `high` finding; the land arrives | Refused `review-not-clear`; nothing invoked; no finding waived. |
| A finding is recorded after rule 3's read and before the verb's | The verb's `stale-verdicts`, passed back; nothing appended, no finding waived. |
| A second judge returns a clear verdict after the card | Refused `stale-verdicts`; the person reads again. |
| A new acceptance changes a verdict's standing, no verdict added | `verdictsDigest` moves; a land with the old one is refused `stale-acceptance`, which is compared first. |
| The act's `verdicts` is `none` | Refused `verdict-required`; nothing invoked. |
| `review land --expect-verdicts none` at a desk, one verdict recorded | Refused `stale-verdicts`; nothing appended. |
| A check is `missing`, or `tamper` is `unchecked` | Refused `review-not-clear`; nothing invoked. |
| The project asks for no judge, so `acceptance` is the only check and `verdicts` is `none` | Refused `verdict-required`; nothing invoked. Rule 3 refuses it too, should a cell sign a digest there. |
| `review show` refuses that run | Refused `review-not-clear`; nothing invoked. |
| The workspace changes after the card | The verb's `candidate-moved`, passed back: the candidate reference never moves. |
| The signed `head` is not the candidate's | Refused `stale-head`; nothing appended. |
| A desk hold is recorded first | Refused `stale-decision`, naming the hold (spec 126). |
| All five match, the review is clear, record at `passkey`, acceptance `accepted` | Recorded `land`; the reason names the act id and `assurance passkey`. |
| The same act delivered again | Refused `act-replayed`. |
| A record at `idp` | Refused `assurance-insufficient`; nothing invoked. |
| The act lacks `head` or `verdicts`, and the body's `expect` carries it | Refused `expectation-missing`. |
| Acceptance is `failed` | Refused: `verdict-required` when no judge ran, `review-not-clear` while a judge's check is `missing`, else the verb's `not-accepted`, passed back. |
| `review land` at a desk with no operand, over a finding | Unchanged. |
| `reviews` would pass 64 KiB | The largest entries send `findings` as `too-many` until it fits. |
| It is still over with no entry carrying findings | The largest entries send `checks` as `too-many` until it fits; those entries offer no Land. |
| It is still over with no entry carrying checks | Whole entries are left out, the latest attempts kept; a run left out is unknown to the reader, and offers no Land. |
| A run with too many checks to send, with nothing else wrong | Its entry says `checks` `too-many`; no entry shows part of the list. |
| `review show` refuses one run of three | Three entries, that one with `next` absent. |
| A finding's summary holds a path and prose | Neither appears in the heartbeat. |

### 3.7 The amended specs

- **Spec 082 section 3.11**: `review show --json` gains `tamper` and
  `verdictsDigest`; `stale-head` and `stale-verdicts` join the 2 column of
  `review land`. **Section 3.1**: `review land` gains the operands.
- **Spec 121 section 3.5**: `hostState` gains `reviews`. **Section 3.6**: the
  Land row; rule 2 ("the worker re-validates nothing the verb validates") gains
  one exception, section 3.4 rule 3 here; rule 3, for a land, no longer falls
  back to the relayed body; rule 4 and R-5, a land is executed at `passkey`
  only, so section 3.13's row for a record at `idp` no longer covers a land;
  `review-not-clear` and `verdict-required` are new reason words.
- **Spec 126 section 3.1 and section 3.2 (R-2)**: two more operands, on
  `review land` alone, and the order of section 3.2 here. Its entry of
  2026-12-09, that `review land` does not bind the verdicts, is replaced
  (section 5).

`run list --json`'s new member (section 3.1) only adds to an answer and amends
no spec.

No acceptance command of the amended specs is replaced, so this spec declares
no `amends_verification`.

## 4. Out of scope

- The card and the act's bytes: the platform's half.
- Land after a failed delivery, and `land open` from any remote surface.
- Ratify and dispatch from the phone.
- The question bridge.
- The smaller `review.hold` subject (section 5): draft spec 186.

## 5. Resolved decisions

**2026-12-22 (owner's decision): the Land spec is drafted.** Draft only.
Ratify and dispatch stay off the phone.

**2026-12-22 (owner's decision): a relayed land needs a passkey**, never the
`idp` step-up.

**2026-12-22 (owner's decision): no land over findings from the phone.** Any
finding or missing check removes Land; such a run is landed at a desk. Where
that is enforced is the entry of 2026-12-23 below.

**2026-12-22 (owner's decision): a finding's text does not leave the host.** Id,
severity and check only.

**2026-12-22 (owner's decision): authority paths leave the host as a count**,
not as names. A run that changed one cannot be landed anywhere: spec 105 has
acceptance fail it, and spec 082 section 3.6 refuses a land on what was not
accepted. Spec 082 section 3.7 names `review land` as how a human decides an
authority change, and that act still meets section 3.6's condition first. The
count tells the person why.

**2026-12-22 (owner's decision): at most 20 reviews are read per heartbeat.**
The cost is unmeasured (section 3.3 rule 3).

**2026-12-22 (owner's decision): `review.hold` gets a smaller subject**:
repository, run and attempt, so Hold is offered when the review is unknown. It
is its own change and not this spec's.

**2026-12-23 (agents' choices, not an owner decision): drafted answers to
items 2 to 7.** Each takes the recommendation this draft carried. No owner act
is claimed: every answer is a draft's, and the owner decides them all by
ratifying this spec or changing it.

- *Item 2: `--expect-head` stays.* The host checks that the commit the person
  signed is the one it holds. Cost: a member that seldom refuses. Comparing
  with the work branch was refused: a commit outside the accepted candidate
  would block a land of it.
- *Item 3: 64 KiB for `reviews`.* Without a bound, 20 entries of 200 findings
  at about 70 bytes each are about 270 KiB, and the hub refuses the heartbeat,
  its acknowledgements included. Check names vary in length, so a count alone
  does not bound the size.
- *Item 4: the runs whose latest attempt started last*, so `run list` gains
  that time. A waiting run behind 20 others is decided at a desk.
- *Item 5: one unreadable review costs one entry*, not Land on every run.
- *Item 6: the host refuses `review-not-clear`.* It is the last place that can
  keep the rule if the cell shows the wrong card. Cost: one read more, and an
  `unchecked` attempt is landed at a desk. Of the 21 attempts with a tamper
  answer in one machine's records on 2026-12-22, 19 read `clean` and 2
  `unchecked`; nothing is measured for Codex.
- *Item 7: `decision.by` names the operator*, within the bounds of section 3.3.

**2026-12-23 (owner's decision, item 128, "bind the verdicts: yes"): `review
land` binds the verdicts.** Former section 6 item 1. It replaces spec 126's
entry of 2026-12-09, "not now", which waited for a phone that can land over
findings; the owner has since decided that it never does, while the gap of
section 1 exists without it. A new check, or a higher judge count, can bring a
verdict after every earlier one returned. Cost: the act's subject gains a
member at the cell, and any new verdict makes the person read again.

**2026-12-24 (owner's decision, "2 to 8 as recommended"): items 2 to 8 follow
the recommendations.** The drafted answers to items 2 to 7 above are now the
owner's. Item 8 is (a): the host also refuses `review-not-clear` when no check
beside `acceptance` is listed. Cost: a project without judges lands at a desk
only.

**2026-12-25 (implementation): the desk half.** An attempt's start time is
`run list`'s `startedAt` (spec 125); section 3.1 needs no second member. With
`--expect-head` or `--expect-verdicts` the candidate reference is read before the
attempt is compared, so one that cannot be read is `candidate-unreadable`
whatever else differs.

**2026-12-25 (implementation): what the host reports.** Where section 3.3 is silent:

- `candidate` is `none` also when `branchHead` is `null`. The candidate's
  reference is gone, so `review land` could not compare the head either.
- A `findings` or `checks` list that is empty is never given up for size: it
  says that nothing was found, and its absence is longer than it is.
- A run whose record names no start time comes after every run with one.
- An operator's name that reads as an absolute or home path is `withheld`, as
  is one outside section 3.3's bounds.
- A list one of whose entries does not read is absent whole, as `not-reported`.

**2026-12-25 (implementation): the limit of 20 reviews stays.** Section 3.3 rule
3 asks for its cost. Twenty reads take about one second of a heartbeat's
fifteen, so no slower period and no smaller limit is needed.

**2026-12-25 (implementation): the relayed land.** Where section 3.4 is silent:

- A land's `attempt`, `head`, `acceptance_digest`, `verdicts` or
  `decision_in_force` that is present in another form is refused
  `body-invalid`, and nothing is invoked.
- The unsigned `expect` member of a relayed body is still required to be an
  object of strings, and no operand of any act is read from it.

**2026-12-31 (implementation): the act's shared vector is pinned.** The platform
publishes one `run.decide` act with the operands a host reads from it. The
relay's test runs that act and compares all five, in order. The file is copied
byte for byte and its digest is asserted. No requirement changes.

## 6. Open for the owner

Nothing is open: items 1 to 8 are answered in section 5. The numbers are kept.

8. **A run with no judge's check.** Answered: (a). Found on 2026-12-23. Where a
   project asks for no judge, `acceptance` is the only check listed. The platform's draft 029 does not offer Land there (its
   section 3.3 condition 6). Section 3.4 rule 3 holds (a), in its clause "no
   check beside `acceptance` is listed"; rule 1 already refuses such a run whose `verdicts` is `none`.
   (a) The host also refuses `review-not-clear` when no check beside
   `acceptance` is listed. (b) That rule stays with the cell.
   Recommendation: (a), for item 6's reason.
   Consequence: with (b), a cell that shows the wrong card can land a candidate
   no judge has read. With (a), a project without judges lands at a desk only.

## Verification

```verify:cli
cargo test -p statecraft-host --locked reviews
cargo test -p statecraft-host --locked relayed_land
cargo test -p statecraft-cli --locked --test review_decision expect_
```

Written by the implementing change.
