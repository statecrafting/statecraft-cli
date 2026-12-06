---
id: "111-run-show-acceptance-in-force"
title: "run show reads the attempt's own outcome record and shows the acceptance accept recorded for the current candidate"
status: approved
implementation: complete
created: "2026-12-06"
summary: >
  Amends spec 005. The reviewable account that run show prints took the
  last outcome record of any subject as the run's outcome. Since spec 082 a
  judge session appends its own outcome records after the attempt's, so a run
  that completed, was accepted, judged, decided and delivered was shown with
  no outcome, its independent result not-recorded, its applied tools the
  judge's and its acceptance candidate-unidentified. The account now reads
  only the attempt's own outcome record. And the account never showed what
  accept recorded, because accept's answer was not in the run record when
  spec 005 was written; spec 082 section 3.5 put it there. The account gains
  one member, acceptanceInForce: the acceptance record in force for the
  attempt whose outcome it reads, naming that record, stale when it is for
  another candidate or an earlier attempt, and not-recorded when there is
  none.
amends:
  - "005-acceptance-and-evidence"
extends:
  # The fold of the reviewable account and the account's one added member.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-acceptance/" }, nature: corrective }
depends_on:
  - "003-work-and-run-semantics"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "082-judges-and-decision"
  - "084-the-run-commits-the-candidate"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The account's outcome record is the run's latest attempt that has an outcome record of subject attempt, and of that attempt the first such record, as the run fold of spec 003 reads it; an outcome record of any other subject (a judge session's, an operation's, a preparation's, a witness's) is never read as the run's outcome, posture, claim, requested or applied tools, or acceptance eligibility."
    anchor: "3-1-the-attempt-s-own-outcome"
  - id: "R-2"
    kind: requirement
    text: "The account carries acceptanceInForce: the latest acceptance record of the attempt whose outcome the account reads, with its id, attempt, word, reason word where recorded, candidate and receipt digest, naming the record it came from as <id>#<run>/<attempt>; the text rendering prints it on its own line."
    anchor: "3-2-the-acceptance-in-force"
  - id: "R-3"
    kind: requirement
    text: "acceptanceInForce is stale when that attempt recorded a candidate commit and the acceptance names another, or when only an earlier attempt has an acceptance record; it is not-recorded when the run has no acceptance record."
    anchor: "3-3-stale-and-not-recorded"
  - id: "I-1"
    kind: invariant
    text: "The account is still folded from the run record alone; every existing member keeps its name and its meaning, acceptance stays the attempt record's own answer, and a run nobody accepted still says no-acceptance and acceptanceInForce not-recorded."
    anchor: "3-4-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "A record holding an attempt's completed outcome, an accepted acceptance and then a judge session's intent and outcome folds to the attempt's outcome and the acceptance, each naming its record; an acceptance for another candidate or an earlier attempt folds stale; a run with none folds not-recorded; and the existing fold tests pass unchanged."
    anchor: "verification"
    inputs:
      - "crates/statecraft-acceptance/src/suite.rs"
      - "crates/statecraft-acceptance/src/outcome.rs"
---

# 111: run show reads the attempt's own outcome record and shows the acceptance accept recorded for the current candidate

## 1. Purpose

`run show` prints spec 005 section 3.9's reviewable account, folded from the
run record and nothing else (spec 006 section 3.9). Two things in that fold
predate spec 082, and a run that went through the whole review path is
shown wrongly because of them.

1. **The outcome record.** The fold took the last record of kind `outcome`
   about the run, of any subject, as the attempt's outcome. Spec 048's
   operation records were already skipped by name. Spec 082 section 3.3
   brackets every judge session with its own `judge-session` intent and
   outcome, appended after the attempt concluded, so for any judged run the
   fold read the judge session's outcome record. It carries no attempt
   outcome word, so the account said the run had no outcome
   (`candidate-unidentified`, "the record carries no outcome for this run"),
   its independent result `not-recorded`, and its applied tools those the
   judge was granted, each value naming the judge session's record. Spec 003
   section 3.3 defines the attempt's outcome record by its subject,
   `attempt`, and the run fold of `session::runs` already reads only that
   one; the account's fold did not.
2. **The acceptance.** When spec 005 was written, `accept` answered and
   recorded nothing in the run record, so the fold answered acceptance from
   the attempt record alone: a `completed` attempt reads `no-acceptance`,
   since `run` never accepts. Spec 082 section 3.5 made `accept` append an
   `acceptance` record to the run record, and `review show` reads it, but
   the account never did. A run that `accept` accepted, with a receipt
   digest recorded, was still shown with "the receipt or its absence by
   name" (spec 005 section 3.9) as absent.

Item 1 is a defect against specs 003 and 005 as written. Item 2 adds a
member to spec 005's account, so this is an amendment.

## 2. Territory

No file is claimed. The fold is `crates/statecraft-acceptance/src/suite.rs`
and the account `crates/statecraft-acceptance/src/outcome.rs`, both spec
005's. `run show` passes the account through unchanged (spec 006 section
3.9), so `crates/statecraft-cli/` does not change.

## 3. Behavior

### 3.1 The attempt's own outcome

The account's outcome record is chosen among the run's records of kind
`outcome` and subject `attempt` (spec 003 section 3.3) only: the latest
attempt that has one, and of that attempt the first one, which is the one
`session::runs` reads ("written once"). Every member the fold reads from the
outcome record (posture, claim, independent result, requested and applied,
and the acceptance eligibility of spec 005 section 3.1.1) is read from that
record and names it.

An outcome record of any other subject is another effect's: a judge
session's (spec 082 section 3.3), an operation's (spec 048), a workspace
preparation's, a refused preparation's archive, or a witness effect's (spec
013). None is ever read as the run's outcome. A run whose attempts
have no `attempt` outcome record is shown as before: the reconciliation
state, never an inferred outcome (spec 006 section 3.9).

### 3.2 The acceptance in force

The account gains one member, `acceptanceInForce`, beside `acceptance`.
Its value is the acceptance record in force (spec 082 section 3.5: the
latest acceptance record of the attempt) for the attempt whose outcome the
account reads, with:

| Member | From the acceptance record |
|---|---|
| `id` | its identity, for example `acceptance-000005` |
| `attempt` | the attempt it was recorded for |
| `acceptance` | its word: `accepted`, `failed`, `not-attempted` or `no-acceptance` |
| `reason` | its reason word, where it records one; omitted otherwise |
| `candidate` | the candidate commit it names, or null |
| `receiptDigest` | the receipt's digest, where one was minted, or null |

and `from_record` naming the record as `<id>#<run>/<attempt>`. A record
that does not decode counts toward nothing, as in `review show`'s fold. The
text rendering prints it after the `acceptance` line:

```text
acceptance in force (<id>#<run>/<attempt>): <word>[: <reason>], candidate <commit>, receipt <digest>
```

with `none` for a missing candidate or receipt.

### 3.3 Stale and not recorded

The acceptance in force answers for the **current candidate**:

- When the attempt's outcome record names a candidate commit (spec 084
  section 3.6) and the acceptance record names another, or none,
  `acceptanceInForce` is `stale`: a record exists for a revision that is no
  longer current.
- When the attempt whose outcome the account reads has no acceptance record
  and an earlier attempt of the run has one, it is `stale` too.
- When the run has no acceptance record, it is `not-recorded`.

An attempt that recorded no candidate (an attempt before spec 084) cannot be
compared from the record alone, so its acceptance in force is shown, naming
the candidate the acceptance recorded.

### 3.4 What does not change

The account is folded from the run record alone. Every existing member
keeps its name and meaning. `acceptance` is still the answer the attempt
record alone gives, so a completed run reads `no-acceptance` there, and a
reader asks `acceptanceInForce` what `accept` recorded. A run nobody
accepted reads `no-acceptance` and `acceptanceInForce: not-recorded`.
The added member leaves every existing member's serialization as it was,
which is the line spec 005 section 3.11 draws between an additive change and
one decided in spec 005.

## 4. Out of scope

- Folding the acceptance record's authority paths, policy digest or
  contract comparison into the account's `authority`, `dimensions` or
  `admission` members, which stay as spec 005's fold leaves them. Their
  notes describe what `run show` folds, not what `accept` found; `review
  show` is the reader of the acceptance record in full.
- `receipt_freshness`. A receipt is stale against a head the branch has
  moved past (spec 005 section 3.10), which the record alone cannot say.
- `review show`, `accept` and the records either writes. Unchanged.

## 5. Resolved decisions

**2026-12-06: an added member, not a changed one.** `acceptance` is typed
as spec 005's `Acceptance`, whose `accepted` form carries the whole
receipt; the run record holds only the receipt's digest, and `run show`
reads nothing else. Rewriting `acceptance` from the record would either
invent a receipt or change the member's shape, which spec 005 section 3.11
leaves to spec 005 itself. An added member is compatible, and it names its
own record, so the two answers are never read as one.

**2026-12-06: the stale word.** Spec 005 section 3.8's three names for
absence include `stale`, "a record exists for a revision that is no longer
current", which is exactly an acceptance of another candidate or of an
earlier attempt. No new word is added.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-acceptance --locked --lib suite::tests::run_show_
```
