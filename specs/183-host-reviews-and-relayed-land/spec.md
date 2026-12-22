---
id: "183-host-reviews-and-relayed-land"
title: "A host reports each review that waits for a person, and executes a relayed land only for the exact head, acceptance, verdicts and decision the person was shown"
status: draft
implementation: pending
created: "2026-12-22"
summary: >
  Amends specs 082, 121 and 126. The phone's judgement card needs what review
  show answers, and no surface carries it to the cell. The host-state type
  gains a reviews member, in closed words, counts, ids and digests. review
  show gains the digest of the verdicts it listed and the tamper answer.
  review land gains two expected-state operands, the candidate's head and that
  digest, because today a verdict that arrives after the person looked is
  waived under their name. A relayed land needs both and a passkey. Ratify and
  dispatch are unchanged and stay off the phone.
amends:
  - "082-judges-and-decision"
  - "121-host-mode-and-hub-login"
  - "126-expected-state-operands"
depends_on:
  - "082-judges-and-decision"
  - "121-host-mode-and-hub-login"
  - "126-expected-state-operands"
  - "129-inbox-publisher"
obligations:
  - id: "R-1"
    kind: requirement
    text: "review show --json answers verdictsDigest, a digest over every verdict record of the latest attempt with its standing, or none when there is no verdict, and tamper, one of clean, found or unchecked."
    anchor: "3-1-what-review-show-gains"
  - id: "R-2"
    kind: requirement
    text: "review land takes --expect-head and --expect-verdicts, compared under the lock before any other refusal; a mismatch refuses stale-head or stale-verdicts and appends nothing."
    anchor: "3-2-two-operands-on-review-land"
  - id: "R-3"
    kind: requirement
    text: "statecraft-cli/host-state/v1 gains reviews: one entry per run read whose review show answers next decide or operator, at most 20 reviews read per heartbeat, each read for that heartbeat and never filled from an earlier one."
    anchor: "3-3-what-the-host-reports"
  - id: "R-4"
    kind: requirement
    text: "A relayed land is executed only when its act carries attempt, head, acceptance digest, verdicts digest and decision in force, all five passed as operands, and its record verifies at assurance passkey."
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

There is also a gap in what a land binds. `review land` lists every finding as
`waived` and every verdict as considered, as they stand when the verb runs.
Spec 126's operands bind the attempt, the acceptance and the decision in
force. None moves when a judge returns a verdict. So a person who saw "no
findings" can have a later `high` finding waived under their name.

## 2. Territory

`crates/statecraft-host/` (the host state in `src/state.rs`, the relay in
`src/relay.rs`), `crates/statecraft-cli/src/decision.rs`, and
`crates/statecraft-cli/src/main.rs`, whose `review_verb` parses the operands
and holds the usage text of `review land`. No new unit is claimed. The
implementing change declares the `extends` edges, as spec 126 section 2 has a
draft do.

## 3. Behavior

### 3.1 What `review show` gains

| Member | Value |
|---|---|
| `verdictsDigest` | SHA-256, lowercase hex, over one line per verdict record of the latest attempt, in record order: the record's `digest`, one space, its `standing` (`counted`, `holds` or `superseded`), a newline. `"none"` when the attempt has no verdict record. |
| `tamper` | `clean`, `found` or `unchecked`: the answer `review decide` already gives its policy (`statecraft_run::review::tamper`). Today `review show` does not say it. |

The digest covers the standing because a new acceptance changes which verdicts
count without adding one. The host alone computes it; every other reader
compares it as an opaque string. Adding members is compatible (spec 006
section 3.4).

### 3.2 Two operands on `review land`

| Operand | Compared with | Mismatch |
|---|---|---|
| `--expect-head <commit>` | `review show --json` `candidate.branchHead` (section 6 item 2) | `stale-head` |
| `--expect-verdicts <digest\|none>` | `verdictsDigest` | `stale-verdicts` |

They follow spec 126 sections 3.1 and 3.2: exact strings, at most once each,
compared under the lock, exit 2 with error kind `stale`, nothing appended. The
order becomes attempt, head, acceptance, verdicts, decision. The refusal
carries `expected` and `current`. `none` is not a value of `--expect-head`:
where `branchHead` is `null`, or `candidate` is, the comparison fails.

Without them the verb is unchanged. `review hold` takes neither: a hold only
withdraws, and a late verdict is no reason to refuse it.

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
| `verdictsDigest` | section 3.1 |
| `findings` | per finding of a verdict whose standing is `counted` or `holds`: the finding's `id` and `severity`, and its verdict's `check` |
| `tamper` | section 3.1 |
| `authorityPaths` | how many paths the acceptance's `authorityPaths` names, a number (section 5) |
| `decision` | `{ digest, value, by }` (section 6 item 7), or `"none"` where it is `null` |
| `delivery` | the `delivery.state` word |

Every digest here is bare lowercase hex with no `sha256:` prefix, as `review
show` already answers record digests.

1. A member the answer lacks is `{ "absent": "<reason>" }`. It is never
   guessed.
2. If `run list` cannot be read for one project, `reviews` is absent as a
   whole, as the worker already does for `questions`.
3. At most 20 reviews are read per heartbeat (section 5). Which 20 is section 6
   item 4. A run that is not listed is unknown to the reader, never settled.
   An entry with more than 200 findings sends `findings` as
   `{ "absent": "too-many" }` (section 6 item 3). The cost of up to 20 `review
   show` reads in each heartbeat, every 15 seconds by default, is unmeasured.
   The implementing change must measure it and report the figure.
4. A check name outside `[A-Za-z0-9_.:-]{1,64}` is sent as `withheld`.
5. Nothing in I-1's list is sent. Spec 129 section 3.4 keeps the same things
   out of an inbox item; its list binds the publisher, and I-1 states it for
   this member.

The inbox item stays spec 129's `candidate`. This member supplies the detail
of its card and raises nothing on its own.

### 3.4 The relayed land

Spec 121 section 3.6's Land row becomes:

`review land <path> <run-id> <operator> <reason> --expect-attempt <n>
--expect-head <commit> --expect-acceptance <d> --expect-verdicts <d>
--expect-decision <d>`

1. All five are read from the act's own subject: `attempt`, `head`,
   `acceptance_digest`, `verdicts`, `decision_in_force`. The unsigned `expect`
   member of the relayed body never supplies or replaces one of them for a
   land. One missing is refused `expectation-missing`; nothing is invoked.
2. A `verdicts` of `"none"` is refused `verdict-required` before anything is
   invoked: no relayed land without a verdict.
3. The record must verify at assurance `passkey`. At `idp` it is refused
   `assurance-insufficient` (spec 121 section 3.6 rule 4 provides the word).
4. Everything else is spec 121 section 3.6's: the pinned root, the act id
   judged once, the operator, the project, the verb's refusal passed back.
5. `reviews`, `verdictsDigest`, both operands and rules 1 to 3 ship in one
   release. The cell offers Land only to a host that reports `reviews`, so a
   host that reported it without comparing the head and the verdicts would land
   unchecked.

The worker already passes spec 126's three operands (spec 121 section 5,
2026-12-22). For a land it still takes one the act lacks from the relayed
body, which rule 1 ends.

### 3.5 What a relayed land never does

It records `land` and stops. It never opens, updates or merges a pull request:
`land open` stays a separate verb that no relayed act invokes. It never
ratifies, never starts a run or a loop, and never lands what acceptance did
not accept. A relayed `run.decide` with any decision but `land` is refused
`unknown-act`, as today.

### 3.6 Scenarios

| Given | Then |
|---|---|
| The person sees no findings; a judge then records a `high` finding; the land arrives | Refused `stale-verdicts`; nothing appended; no finding waived. |
| The workspace changes after the card | The verb's `candidate-moved`, passed back: the candidate reference never moves (section 6 item 2). |
| The signed `head` is not the candidate's | Refused `stale-head`; nothing appended. |
| A desk hold is recorded first | Refused `stale-decision`, naming the hold (spec 126). |
| All five match, record at `passkey`, acceptance `accepted` | Recorded `land`; the reason names the act id and `assurance passkey`. |
| The same act delivered again | Refused `act-replayed`. |
| A record at `idp` | Refused `assurance-insufficient`; nothing invoked. |
| `verdicts` is `none` | Refused `verdict-required`; nothing invoked. |
| The act lacks `head`, and the body's `expect` carries one | Refused `expectation-missing`. |
| Acceptance is `failed` | The verb's `not-accepted`, passed back. |
| `review land` at a desk with no operand | Unchanged. |
| A finding's summary holds a path and prose | Neither appears in the heartbeat. |

### 3.7 The amended specs

- **Spec 082 section 3.11**: `review show --json` gains `verdictsDigest` and
  `tamper`; `stale-head` and `stale-verdicts` join the 2 column of `review
  land`. **Section 3.1**: `review land` gains the two operands.
- **Spec 121 section 3.5**: `hostState` gains `reviews`. **Section 3.6**: the
  Land row; rule 3, for a land, no longer falls back to the relayed body; rule
  4 and R-5, a land is executed at `passkey` only, so section 3.13's row for a
  record at `idp` no longer covers a land; `verdict-required` is a new reason
  word.
- **Spec 126 section 3.1 and section 3.2 (R-2)**: two more operands on `review
  land` alone, and the order of section 3.2 here. **Section 4 and section 5
  (2026-12-09)** say that `review land` does not bind the verdicts: section 6
  item 1.

No acceptance command of the amended specs is replaced, so this spec declares
no `amends_verification`.

## 4. Out of scope

- The card and the act's bytes: the platform's half.
- Land after a failed delivery, and `land open` from any remote surface.
- Ratify and dispatch from the phone.
- The question bridge.
- The smaller `review.hold` subject (section 5). That change also has to settle
  spec 121 section 3.6 rule 3, which refuses a hold without the acceptance and
  decision operands `expectation-missing`.

## 5. Resolved decisions

**2026-12-22 (owner's decision): the Land spec is drafted.** Draft only.
Ratify and dispatch stay off the phone.

**2026-12-22 (owner's decision): a relayed land needs a passkey**, never the
`idp` step-up.

**2026-12-22 (owner's decision): no land over findings from the phone.** Any
finding or missing check removes Land; such a run is landed at a desk. Where
that is enforced is section 6 item 6.

**2026-12-22 (owner's decision): a finding's text does not leave the host.** Id,
severity and check only.

**2026-12-22 (owner's decision): authority paths leave the host as a count**,
not as names.

**2026-12-22 (owner's decision): at most 20 reviews are read per heartbeat.**
The cost is unmeasured (section 3.3 rule 3).

**2026-12-22 (owner's decision): `review.hold` gets a smaller subject**:
repository, run and attempt, so Hold is offered when the review is unknown. It
is its own change and not this spec's.

**2026-12-22 (filing note, not a decision): what was checked when this draft
was filed.** The text came from another session and was read against this
repository's `main` and the platform's.

- `--expect-head` reads the candidate reference, so where that cannot be read
  the verb refuses `candidate-unreadable` before comparing, as spec 126 section
  5 (2026-12-19) has it for its own operands.
- A finding's `id` is the first twelve hex digits of a SHA-256 over its path,
  line and summary (spec 068 section 3.2). It carries no text, but someone who
  can guess all three can confirm the guess.
- Spec 082 section 3.7 says `review land` is how a person decides an authority
  change. Its section 3.6 and the code refuse a land on any acceptance that is
  not `accepted`, and spec 105 has acceptance fail such a candidate. So
  it cannot be landed from the phone or at a desk, and the count tells the
  person why. The sentence in 082 is not changed here.
- `review show` answers `candidate.branchHead`, `statecraft_run::review::tamper`
  exists and is what `review decide` reads, and record digests come from
  `digest_bytes`, which writes 64 lowercase hex with no prefix.
- Spec 129 is `pending` and its `candidate` items are not built. Until they
  are, no such item exists for this member to detail.

## 6. Open for the owner

The owner's answers of 2026-12-22 are in section 5. The items below were found
when the draft was filed, or go further than those answers.

1. **Whether `review land` binds the verdicts now.** On 2026-12-09 the owner
   decided "not now" (spec 126 section 5): such an operand is added when the
   phone can land over findings. The owner has since decided that the phone
   never does. This draft adds the operand anyway, for another reason: a
   verdict that arrives after the person looked is waived under their name.
   (a) Add `--expect-verdicts` now, replacing the decision of 2026-12-09. (b)
   Keep that decision, and drop the operand, `verdictsDigest` and rule 2 of
   section 3.4.
   Recommendation: (a). A new check, or a higher judge count, can bring a
   verdict after every earlier one returned.
   Consequence: with (a), ratifying this spec replaces that entry of 126. With
   (b), a late finding can be waived by a person who never saw it, and the
   platform's half drops `verdicts` from what Land signs.

2. **What `--expect-head` catches.** `branchHead` is the head of the attempt's
   candidate reference, which is created once and never moved (spec 084
   sections 3.4 and 3.7). A new commit on the work branch does not change it.
   `review land` already refuses a changed workspace `candidate-moved`, and
   `--expect-acceptance` already binds the candidate. So the operand fires only
   when the reference is gone, when the signed head was never this candidate's,
   or on an attempt that recorded no candidate.
   (a) Keep the operand, as section 3.6's second and third rows have it. (b) Drop
   the operand and the act's `head`. (c) Compare with the work branch instead.
   Recommendation: (a). The host then checks that the commit the person signed
   is the one it holds, at little cost.
   Consequence: with (a), the text stands. With (b), the
   platform's half drops `head`. With (c), a commit that is not part of the
   accepted candidate blocks a land of it.

3. **The size of `reviews`.** The bound of 200 findings in an entry is this
   draft's, not an owner's answer. The hub takes at most 128 KiB of `hostState`
   (platform spec 008 section 3.3). A finding is about 70 bytes here, so 20
   entries of 200 findings are about 270 KiB, and the hub refuses the value.
   (a) A bound of 64 KiB on `reviews`: from the largest entry down, `findings`
   is sent as `{ "absent": "too-many" }` until the member fits. (b) A smaller
   count, for example 40 findings in an entry.
   Recommendation: (a). Check names vary in length, so a count alone does not
   bound the size.
   Consequence: without either, one host with many findings can lose its whole
   heartbeat, its acknowledgements included.

4. **Which 20 reviews are read.** The owner fixed the number, not the choice.
   The text as first drafted said "newest attempt first", but no verb answers an
   attempt's start time (spec 121 section 5, 2026-12-19).
   (a) The runs whose latest attempt started last, with `run list --json`
   gaining that time. (b) The runs in the reverse of `run list` order, which
   needs no new member but places a rework by its run's first attempt.
   Recommendation: (a). A reworked run is often the one that waits.
   Consequence: either way, a waiting run behind 20 others is not listed, the
   phone shows it as unknown, and it is decided at a desk.

5. **One review that cannot be read.** `review show` can refuse one run, for
   example `candidate-unreadable`. Section 3.3 covers a failed `run list` only.
   (a) `reviews` is absent as a whole, as `questions` is when one `run show`
   fails. (b) That run gets an entry with `project`, `run`, `attempt` and
   `next` as `{ "absent": "<reason>" }`, and the rest are sent.
   Recommendation: (b). The list still says what it does not know, and one
   damaged run does not hide the others.
   Consequence: with (a), one such run removes Land for every run on the host.

6. **Whether the host itself refuses a land over findings.** The owner decided
   that the phone never lands over a finding or a missing check. Here only the
   cell keeps that rule: a relayed land that names the current verdicts is
   executed whatever they say.
   (a) The worker reads `review show` before it invokes the verb and refuses a
   land `review-not-clear` when a finding is listed, a check is `missing` or
   `tamper` is not `clean`. (b) The rule stays with the cell.
   Recommendation: (a). The host is the last place that can keep the rule if
   the cell shows the wrong card.
   Consequence: with (a), spec 121 section 3.6 rule 2 ("the worker re-validates
   nothing") gains an exception and the relay gains a reason word. A check
   asked between that read and the land is still not caught. Requiring
   `clean` is seldom in the way: of the 21 attempts with a tamper answer in
   this machine's records on 2026-12-22, 19 read `clean` and 2 `unchecked`.
   None is known to be a Codex attempt, so nothing is measured for that adapter.

7. **What `decision.by` sends.** In `review show` it is an object: an
   operator's `name`, or the policy's digest and layer. A name typed at a desk
   is free text of any length.
   (a) `{ "kind": "operator", "name" }`, the name sent only when it is 1 to 254
   bytes of printable ASCII and else as `withheld`, or `{ "kind": "policy" }`.
   (b) `kind` alone.
   Recommendation: (a). Platform spec 010 section 3.3 has the card show who
   decided, and spec 129 section 3.6 already sends operator names.
   Consequence: with (b), the card says that a person held the run and not who.

## Verification

```verify:cli
cargo test -p statecraft-host --locked reviews
cargo test -p statecraft-cli --locked --test review_decision expect_
```

Written by the implementing change.
