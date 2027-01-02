---
id: "218-who-wrote-a-delegated-change"
title: "The gate learns who wrote a change from two records its author's host signed, checks a critical kind's judges itself, and says which limits only the cell checked"
status: approved
implementation: in-progress
created: "2027-01-02"
summary: >
  Amends spec 172 for a delegated act. Its gate must see that the delegate does
  not decide on its own work, and nothing it is given says who wrote the change.
  The act's bundle now carries two records signed by the author's host, the
  acceptance and the attempt's session, and the gate compares the accepted
  content with the change in front of it. Of the three limits a policy can set,
  the gate checks the one on critical kinds from the same records. The daily cap
  and the one on the principal's own work are the cell's alone, and the gate's
  answer says so.
amends:
  - "172-signed-act-verification"
extends:
  # The reader of a delegated act and its tests.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
depends_on:
  - "127-host-signing-key"
  - "170-admission-policy-v3"
  - "172-signed-act-verification"
  - "187-delivered-commit-binding"
  - "216-acceptance-without-a-session"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A delegated `spec.complete` or `review.exception` is admitted only where the acceptance it cites reads `accepted` for the tree of section 3.2, and for every attempt whose acceptance in the bundle names that tree, whatever its word, the bundle carries that acceptance and an `attempt-session` record of the same run and attempt that names a session, all signed by the key the pinned root set enrols for one and the same host; each such attempt is an author, each judge record the act cites names a session other than every author's, and nothing the cell or the act states about an author is taken."
    anchor: "3-1-who-wrote-the-change"
  - id: "R-2"
    kind: requirement
    text: "The tree the acceptance is compared with is, for a `review.exception`, the head's, and for a `spec.complete` the delivered commit's as spec 187 section 3.4 recomputes the head from it; until that recomputation is built, every delegated `spec.complete` is refused `delegation-not-admitted`."
    anchor: "3-2-the-tree-that-is-compared"
  - id: "R-3"
    kind: requirement
    text: "Where the policy link in force sets `critical` on the act's kind, each judge record the act cites comes from a host other than every author's, as the enrolled keys show, or from the cell; where it does not, the act is refused `delegate-is-author`."
    anchor: "3-3-the-three-limits"
  - id: "R-4"
    kind: requirement
    text: "Where the link in force sets `cap` or `distinct` on the act's kind, `act verify` does not refuse for it, and its answer names each of the two that is set as the cell's alone to check, in the human rendering and as the member `cellOnly` with `--json`; the gate prints them with its verdict."
    anchor: "3-3-the-three-limits"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.5's table gives the result that row names, over bundles made with throwaway keys."
    anchor: "3-5-scenarios"
    inputs:
      - "crates/statecraft-envelope/src/delegated_act.rs"
      - "crates/statecraft-cli/tests/act_verify.rs"
---

# 218: Who wrote a change a machine decides on, and the limits it decides within

## 1. Purpose

An owner can let a delegate decide some things in their place. The cell checks such a
decision, and for a few kinds the gate in the repository's CI checks it again, so that a
broken cell cannot pass one (spec 172 section 3.6). The gate must see that the delegate
does not decide on its own work. Today nothing it is given says who wrote the change.

A policy can also set three limits on a delegate: `cap`, so many acts of a kind a day;
`distinct`, never on its own principal's work; and `critical`, only with judges from
another host. Since 2026-12-29 the gate refuses every delegated act where one is set
(spec 172 section 5).

The owner decided both on 2027-01-02, as recommended.

## 2. Territory

This spec establishes no file. The implementing change edits the reader of a delegated
act in `crates/statecraft-envelope/`, the verb `act verify` in `crates/statecraft-cli/`
and the gate script of the setup profile in `crates/statecraft-home/`, and declares its
`extends` edges there. This text declares none.

## 3. Behavior

### 3.1 Who wrote the change

The bundle of a delegated `spec.complete` or `review.exception` carries two records that
the author's host signed:

| Record | What it shows |
|---|---|
| The acceptance (spec 216 section 3.1) | the run, the attempt and the content that was accepted |
| `attempt-session` (spec 216 section 3.3) | the provider's session of that run and attempt |

The gate reads each author from them alone:

1. Each has its host signature line, by the key the pinned root set enrols for that
   host, in its window and not revoked (spec 170 section 3.4 rule 4).
2. Both name the same run and attempt, and one host signed both.
3. The acceptance's tree, format included, is the tree of section 3.2. The one the act
   cites also reads `accepted`.
4. The session is not empty. Where a bundle has more than one `attempt-session` record of
   an attempt, each session in them is an author's.

**Every attempt with that tree is an author,** whatever its acceptance's word. An attempt
can hand in the content an earlier one wrote without changing it, and one whose checks
failed wrote its content too. Reading one of them would let a judge in another writer's
session count. An attempt whose acceptance in the evidence names no tree is an author too:
the cell puts such a record there only where it was submitted for a revision of this tree.
Its session is compared like any other, and the missing tree alone refuses nothing. An
acceptance that cannot be read names no attempt, so its author's session is not known.

The gate trusts the host's signature, compares the content with the change in front of
it, and asks the cell nothing. The cell's own word for which run registered the change is
not read, even where the bundle has it.

**The judges.** Each judge record the act cites names a session other than every
author's. One that it does not cite is read for `findings` alone, which bars the act. The
rest of spec 172 section 3.6 item 8 stands.

A change for which an author lacks either record is refused `delegate-is-author`, the
platform's word for evidence that does not show independence.

**What follows from it.**

- **Only changes made by a run.** A change written by hand, or outside the product, has
  neither record. A delegate can never decide it, and the owner does.
- **Only attempts that handed in this content are compared.** Where a second attempt
  builds on the first one's work and changes it, the first session wrote part of the
  change and is not looked at.
- **An acceptance the bundle leaves out is not seen.** The bundle is to hold every one in
  force for the content, and a broken cell can omit one. That author's session is then
  not known.
- **The deciding attempt is the cell's to check.** The bundle does not carry the act's
  Execution block, so the gate cannot see whether the attempt that decided is an
  author's. That was so before this text.
- **A host that lies about its own sessions is not caught.** The owner accepted that on
  2026-12-18. Section 3.3's check of a critical kind is the answer to it.

### 3.2 The tree that is compared

- **`review.exception`:** the head's tree, which is also the tree the act binds (spec 172
  section 3.6 item 10).
- **`spec.complete`:** a completion adds one line to the accepted content, so the head's
  tree is never the accepted one. The tree is that of the delivered commit, from which
  spec 187 section 3.4 recomputes the head. `ci-gate` does that recomputation and hands
  the verb the tree as an operand, because the verb reads no repository.

Until spec 187's recomputation is built, every delegated `spec.complete` is refused
`delegation-not-admitted`, the word for a delegated act whose rules are not all built.
Once it is, a missing or another tree is `delegate-is-author` as everywhere else. So
completions come after review exceptions.

A `spec.ratify` has no author's run and asks for no evidence. This section and section
3.1 do not touch it.

### 3.3 The three limits

The limits are read from the policy link in force, as spec 172 has it.

| Limit | Who checks it | What the gate does |
|---|---|---|
| `critical` | the gate | each judge record the act cites is signed by the enrolled key of a host other than every author's, or is the cell's own; otherwise `delegate-is-author` |
| `distinct` | the cell alone | does not refuse for it, and says so |
| `cap` | the cell alone | does not refuse for it, and says so |

No record that reaches the gate names the person behind every change, and only the cell
sees all the acts of a day. A statement about either in the bundle would be the cell's
word again and add nothing.

**What the answer says.** With `--json`, `act verify` gains `cellOnly`, a list that
holds `cap`, `distinct` or both, in that order, where the link sets them for the act's
kind. It is absent where none is set. The human answer has one line for each, for
example `cap: the cell's alone to check`. It says whose check it is, not that it was
made. Both stand beside an admission and a refusal alike, and `ci-gate` prints them with
its verdict.

**What a broken cell could then do.** It could pass more acts in a day than the owner
set, or one on the principal's own work. It still could not make an act the delegate did
not sign, or one outside what the owner granted.

**A `spec.ratify`** has no judge. This text does not change what spec 172 section 5 has
for `critical` on that kind: the act is refused `delegation-not-admitted`, as today.

### 3.4 What does not change

Every other condition of spec 172 section 3.6, its words and its order; an owner's act; a
project that declares no `delegated`; and the evaluator's rule on a delegated decision
(specs 170 and 216), which has the cell's entries before it. No act is admitted by this
text alone: the gate calls no reader of a delegated act until all of section 3.6 is
built.

### 3.5 Scenarios

Every other condition of spec 172 section 3.6 holds in each row. The kind is
`review.exception` where the row names none.

| The bundle | The act |
|---|---|
| Both records, by the author's host; a judge in another session | admitted |
| No `attempt-session` record, or no acceptance | refused `delegate-is-author` |
| The two records name different attempts, or two hosts signed them | refused `delegate-is-author` |
| An acceptance of another tree, or of the same id in another format | refused `delegate-is-author` |
| One of the two unsigned, or signed by a key the pinned root set does not enrol | refused `delegate-is-author` |
| Two attempts accepted with this tree, both records for each; a judge in a third session | admitted |
| The same, and the judge in the session of either | refused `delegate-is-author` |
| The same, where one of the two acceptances does not read `accepted` and the act cites the other; a judge in the session of either | refused `delegate-is-author` |
| An acceptance that does not read `accepted`, cited | refused `delegate-is-author` |
| Two `attempt-session` records of one author, and a judge in the session of either | refused `delegate-is-author` |
| A judge record the act does not cite, with `no-verdict`, in an author's session | admitted: it is read for `findings` alone |
| The same with `findings` | refused `judge-findings` |
| The same two authors, and one of the two without its `attempt-session` record | refused `delegate-is-author` |
| An `attempt-session` record of an attempt with no acceptance in the bundle, beside a whole author | admitted: it shows nothing |
| A judge in the session `attempt-session` names | refused `delegate-is-author` |
| The cell's entry names another run as the author, and the two records agree | admitted: the entry is not read |
| `critical`, the judge from the author's host in another session | refused `delegate-is-author` |
| `critical`, the judge from another enrolled host | admitted |
| `cap` and `distinct` | admitted, `cellOnly` is `["cap", "distinct"]` |
| `distinct`, and a judge in the author's session | refused `delegate-is-author`, `cellOnly` is `["distinct"]` |
| `critical` on a `spec.ratify` | refused `delegation-not-admitted`, as today |
| A `spec.complete`, before spec 187's recomputation is built | refused `delegation-not-admitted` |
| A `spec.complete`, once it is, whose delivered commit has another tree than the acceptance | refused `delegate-is-author` |

### 3.6 The platform

Platform spec 021 leaves both questions open (its O-17 and O-18) and has the gate refuse
where a limit is set. Its text is to say the same as section 3.1 and section 3.3, and its
bundle `statecraft/delegated-act/v1` is to carry the `attempt-session` record of each
attempt whose acceptance it holds. The act does not cite it. It is also to show for each
record which of the act's `cites` names it: an act cites a record by its attestation, and
an item of that bundle holds the record and its signature alone today. Where an acceptance
of the content has no host signature, the cell makes no bundle, since leaving it out would
hide an author. The change here is not released before that text is approved and the
shared vector has its cases, so that the two never read one bundle in two ways. Nor is it
released while a grant can name one of these kinds and the cell does not yet check
`distinct` and `cap` for it. No grant can today.

## 4. Out of scope

- The cell's own checks of the three limits, and how it counts a day.
- Comparing the session of every attempt of a run.
- Spec 187's recomputation itself.

## 5. Resolved decisions

**2027-01-02 (owner's decision of that date, as recommended).** The gate learns who wrote
a change from two records signed by the author's host and compares them with the change.
It checks the rule on another host for critical kinds itself. The cell alone checks the
daily limit and the rule on the principal's own work, and the gate's answer says so. The
answer does not ratify this draft.

- **Why two signed records.** The gate exists so that a broken cell cannot pass an act. A
  host's signature does not pass through the cell's word, and the content is compared
  with what Git holds.
- **What this text adds to the decision.** Every attempt with an acceptance of the content
  is an author, whatever its word; a judge record the act does not cite is read for
  `findings` alone; a missing record is `delegate-is-author`; a delegated `spec.complete`
  is refused `delegation-not-admitted` until spec 187's recomputation is built.
- **What it costs.** A change that no run made can never be decided by a delegate, and
  the cell has to send one more record.

**2027-01-02 (owner's decision of that date, as recommended).** Where a policy sets `critical`
on `spec.ratify`, the gate refuses the delegated act `delegation-not-admitted`. The limit
asks for judges from another host, and a ratification has none. Cost: an owner who wants a
delegate to ratify leaves `critical` off that kind.

**2027-01-02 (implementation): what a cited record's item has to hold.** The item of a
record the act cites also carries its attestation and its claim, and each names the next by
digest. An item whose parts do not name each other, or an attestation the act does not
cite, is `bundle-malformed`. An item with neither is read as a record the act does not cite. An id that no item has is `delegate-is-author`, and so are two
cited acceptances. The act's id covers the chain, so the issuer's signature on that
attestation is not asked for. Cost: a longer bundle for each record cited.

**2027-01-02 (implementation): an item by the issuer is `bundle-malformed`.** Section 3.3
lets a judge of the cell's own serve a critical kind. No spec defines a record that a cell
produces, and the issuer signs for every record it only received, so such an item could not
show whose record it is. Cost: none today, since no cell runs a judge.

**2027-01-02 (implementation): the verb's part of the limits comes with the verb.** The
reader gives the list for `cellOnly`. `act verify` prints it once it reads a delegated act,
which it does not before all of spec 172 section 3.6 is built (section 3.4). Cost: until
then this spec is not complete.

## 6. Open for the owner

Nothing.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --test delegated_act author_
cargo test -p statecraft-envelope --locked --test delegated_act limits_
cargo test -p statecraft-cli --locked --test act_verify cell_only_
```
