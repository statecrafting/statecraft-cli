---
id: "219-every-author-and-every-finding"
title: "A delegated decision's judges are compared with every attempt that wrote the content, and a judge's findings about the content bar it whatever acceptance they name"
status: approved
implementation: in-progress
created: "2027-01-02"
summary: >
  Amends spec 170 in two places where it reads too little. It compares the judges
  with the one attempt the registration names, although two attempts can have
  written the same content, so the first one's session could judge its own work.
  And it reads only findings that name the acceptance in force, so accepting the
  same content again sets an earlier judge's findings aside. Every attempt with an
  acceptance of the tree is now an author, and every finding about the tree bars.
  What the cell recorded before it registered the decided revision is not in the
  bundle, and the reader says so with each delegated decision it counts.
amends:
  - "170-admission-policy-v3"
extends:
  # Sections 3.1 to 3.3 in the evaluator and in the reader.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
depends_on:
  - "082-judges-and-decision"
  - "123-run-record-submission"
  - "170-admission-policy-v3"
  - "190-delegated-bundle-reader"
  - "216-acceptance-without-a-session"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Every attempt with an acceptance of the candidate's tree in force, format included and whatever its word, is an author; each author's session is read from its own `attempt-session` record, and a delegated decision counts only where each judge record it counts on names a session other than every author's and, for a critical kind, comes from a host other than every author's or from the cell, and the decision's own `via.execution` names no author."
    anchor: "3-1-every-author"
  - id: "R-2"
    kind: requirement
    text: "A judge record with `findings` about the candidate bars a delegated decision, whatever acceptance it names and whoever signed it: one whose acceptance has the candidate's tree, format included, or whose acceptance cannot be read or names no tree and which was submitted for a revision of that tree; no waiver is read."
    anchor: "3-2-every-finding"
  - id: "R-3"
    kind: requirement
    text: "Both rules are read over the whole bundle, the records submitted for other revisions included; a run record that is erased or does not read leaves every delegated decision of the bundle uncounted, unless what is left shows that it is no run record; and each delegated decision that counts is reported with the sentence that what was recorded before the decided revision is the cell's word; no release counts a delegated decision before the cell itself compares every author and reads every finding."
    anchor: "3-3-what-the-bundle-shows"
  - id: "R-4"
    kind: requirement
    text: "Where a delegated decision is among the decisions and the recorded admission does not follow from the whole bundle but follows from the records before its own entry, the reader answers that it is not reproduced and names the later record, never that it diverges and never success; it answers the same, naming each erased record, where run records from before that entry were first erased after it and the recorded decision and reasons are exactly those given for some content those records could have had."
    anchor: "3-4-a-record-that-came-in-after-the-admission"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.6's table gives the result that row names, over bundles made with throwaway keys."
    anchor: "3-6-scenarios"
    inputs:
      - "crates/statecraft-envelope/src/admission.rs"
      - "crates/statecraft-envelope/src/bundle/evidence.rs"
      - "crates/statecraft-envelope/tests/decision_bundle.rs"
---

# 219: Every author of the content, and every finding about it

## 1. Purpose

Spec 170 lets a delegate's decision count only on evidence that others made. Two of its
rules read too little to show that.

**Two attempts can write the same content.** Attempt A writes it in session a. Attempt B
changes nothing, is accepted with the same tree in session b, and its revision is the one
decided on. Spec 170 section 3.4 rule 3 compares the judges with B alone. A judge in
session a then counts as independent of work that session a wrote.

**Accepting again sets a finding aside.** Spec 170 section 3.4 rule 1 reads only findings
that name the acceptance in force. A judge reports `findings`, the host runs `accept` again
on the same content, another judge reports `no-findings`, and the first judge's word is no
longer looked at. On the host such findings hold under every later acceptance of the same
candidate (spec 082 section 3.5).

No delegated decision counts in any release, so neither gap has let one through.

## 2. Territory

This spec establishes no file. The implementing change edits the evaluator and the bundle
reader in `crates/statecraft-envelope/` and declares its `extends` edge there. This text
declares none.

## 3. Behavior

### 3.1 Every author

> Every attempt with an acceptance of the candidate's tree in force, whatever its word, is
> an author. Each judge record the decision counts on names a session other than every
> author's, and for a critical kind comes from a host other than every author's, or from
> the cell. The deciding attempt is none of them.

- The acceptance in force is an attempt's last. Its word does not matter here: an attempt
  whose checks failed wrote its content too. The acceptance the decision rests on must
  still read `accepted`.
- Each author's session is read from its own `attempt-session` record (spec 216 section
  3.3). Where there are several for one attempt, each session in them is an author's.
  Where an author has none, the decision counts as none, `authoring-session-unrecorded`.
- An attempt whose last acceptance names no tree is an author where that acceptance was
  submitted for a revision of the candidate's tree. One that cannot be read names no
  attempt, and section 3.3 says what it does.
- The attempt the registration names (spec 170 section 3.3 condition 2) is always one of
  the authors. Where no acceptance makes it one, the decision counts as none,
  `no-acceptance`.
- Condition 3 of that section, that the deciding attempt is not the authoring one, is
  asked for every author.

### 3.2 Every finding

> Findings about the candidate bar, whatever acceptance they name and whoever signed them.

- **The tree.** A judge record names no tree, so its tree is that of the acceptance it
  names. It is about the candidate where that tree is the candidate's, format included.
- **An acceptance that cannot be read, or that names no tree.** The record is then about
  the candidate where it was submitted for a revision of that tree. Which revision that
  was is the cell's word.
- **A signature that is missing or does not verify** does not take a finding away.
  Otherwise whoever wants it gone could leave the signature out. A record that says
  `no-findings` still needs its signature, as spec 170 section 3.4 rule 4 has it.
- **A waiver is not read.** An operator can waive a finding on their host (spec 082), and
  that record can be submitted. It is an operator's word on a host and no person's
  verified act.

The decision then counts as none, `judge-findings`. Where a finding is wrong, other
content gets past it, or a person's own decision, which this rule does not touch.

### 3.3 What the bundle shows

Two attempts have two candidate commits, so two revisions. A bundle's entries run from the
decided revision's registration to the scope's head (platform spec 005 B-4), the entries
about other revisions included. Both rules are read over all of them, whenever the attempt
itself was made.

**Not seen: what was recorded earlier.** An attempt with the same tree whose records came in
before the decided revision was registered is not in the bundle, and neither are findings
that came in by then. The cell has them and compares them when the decision is made. So
each delegated decision that counts is shown with this sentence: "That no earlier attempt
wrote this content and no earlier finding speaks against it, or that the cell compared
them, is the cell's word."

What comes in later is in the bundle. A late finding whose acceptance came in earlier bars
by section 3.2's rule on an acceptance that cannot be read.

**Not seen by the cell either: what a host kept back.** Spec 123 section 3.4 withholds a
record that holds a secret or a local path, an acceptance and a judge's findings included.

The gate (spec 218) reads every attempt and every finding in the evidence it is handed. It
cannot see one that the cell left out. This spec does not change that.

**Erased or unreadable.** A run record of the bundle that is erased or does not read could
be an author's or a judge's with findings. Every delegated decision of that bundle then
counts as none, by the first condition of spec 170 that is missing for it. It is read past
only where what is left shows that it is no run record at all.

### 3.4 A record that came in after the admission

The reader evaluates again what the cell recorded as the admission, over every record of
the bundle. A finding, an author's record or a revocation that came in after the admission
can take a delegated decision out of the count. Today the reader would then answer
`diverged`, as if the cell had recorded something wrong.

Where the two answers differ, the reader evaluates once more with the records that stand
before the admission's own entry. Where that gives what the cell recorded, the answer is
`not reproduced`, with this reason: "the admission follows from the records before it; a
later record speaks against it", and the later record's digest and kind. It is no success
and no divergence. Where it does not give what was recorded, the answer stays `diverged`.

This holds only where a delegated decision is among the decisions. It holds in both
directions: a later judge's record can also make a decision count that did not.

**A run record that was erased after the admission.** The reader can no longer tell what
it said, and by section 3.3 it then counts no delegated decision of the bundle. So an
honest admission would read as `diverged`. The answer is `not reproduced`, and it names
each such record, where all of this holds:

- The record came in before the admission's entry, and its first tombstone after it.
- What the cell recorded, decision and reasons, is exactly what the rules give for some
  content these records could have had. One record can have been an author's session, the
  acceptance in force, one judge's `no-findings`, or nothing these rules read. What needs
  more records than were erased is explained by none of them.

Otherwise the answer stays `diverged`. It also stays so where something else was erased: a
signature line alone, the record of a chain, a decision or its act, or whatever said that
an artifact was a run record. A record erased before the admission is read as section 3.3
has it. This is the rule spec 199 section 3.6 has for a change request.

**An `admit` recorded before its evidence came in** reads as `reproduced` once the evidence
is there, as it does without this spec. That answer says that the whole record supports the
admission, not that it did when the cell recorded it.

**The order of the entries is the cell's word.** The chain shows that it was not changed
afterwards. It does not show when a record reached the cell, and a cell could enter a
finding late.

### 3.5 What does not change

Every decision without a delegation; policy versions 1 and 2, and version 3 switched off;
every other condition of spec 170 and of the specs that amend it; and the hold of spec 179
section 3.2. The gate's rules for a delegated act are spec 218's.

### 3.6 Scenarios

Every other condition of spec 170 holds in each row. The words are those of the evaluator today.

| The bundle | The decision |
|---|---|
| One author, a judge in another session | counts |
| Two attempts accepted with this tree, a judge in a third session | counts |
| The same, the judge in the session of either | none, `same-session` |
| The same, where the other attempt's acceptance reads `failed` | none, `same-session` |
| The same, and the other attempt has no `attempt-session` record | none, `authoring-session-unrecorded` |
| The other attempt's records came in after the decided revision, the judge in its session | none, `same-session` |
| They came in before it, the judge in its session | counts, with section 3.3's sentence; comparing it is the cell's part |
| The acceptance came in before the decided revision, and `findings` on it after | none, `judge-findings` |
| The other attempt's last acceptance names no tree and was submitted for a revision of this tree, the judge in its session | none, `same-session` |
| A critical kind, and the judge from the other author's host | none, `judge-from-authoring-host` |
| The deciding attempt is the other author | none, `authoring-attempt` |
| `findings` under an earlier acceptance of this tree, then a new acceptance and `no-findings` | none, `judge-findings` |
| The same, the `findings` unsigned | none, `judge-findings` |
| `findings` whose acceptance is not in the bundle, submitted for a revision of this tree | none, `judge-findings` |
| `findings` whose acceptance names no tree, submitted for a revision of this tree | none, `judge-findings` |
| Either of the two, submitted for a revision of another tree | the finding is not read |
| `findings` about another tree | the finding is not read |
| `findings`, and an operator's waiver of it | none, `judge-findings` |
| A run record is erased, or cannot be read | none |
| An artifact is erased, and what is left shows that it is no run record | read past |
| The admission was recorded as `admit`, and `findings` came in after it | none; the admission is `not reproduced`, and the finding is named |
| The same, and a revocation instead of `findings` | the same, and the revocation is named |
| The `findings` came in before the admission's entry, and `admit` was recorded | none; the admission is `diverged` |
| `admit` was recorded, and the judge's record was erased after it | none; the admission is `not reproduced`, and the erased record is named |
| The same, and other `findings` came in before the admission's entry | none; the admission is `diverged` |

### 3.7 The platform

Platform spec 021 B-4 and platform spec 009 section 3.6a are to say sections 3.1 and 3.2 in
the same sense, so that the cell and this reader count alike. The change here is not
released before those texts are approved. The bundle's form does not change.

**No release counts a delegated decision before the cell itself compares every author and
reads every finding** of the repository's record when such a decision is made (platform
spec 009 section 3.6a). Section 3.3's sentence is true only of such a cell.

## 4. Out of scope

- The gate's own reading of a delegated act (spec 218).
- An author whose content another attempt took over and changed: its tree is another one.
- An attempt that wrote this content and has no acceptance, or whose last acceptance names
  other content: an earlier one does not count. Such an author is not compared.
- A host that lies about its own sessions (spec 170 section 3.4 rule 3, accepted on
  2026-12-18).
- Telling that an `admit` was recorded before its evidence came in (section 3.4). The
  reader could say it with the same second evaluation; that is for a later spec.

## 5. Resolved decisions

**2027-01-02 (drafting): a finding bars unsigned.** Spec 170's evaluator refuses for
findings before it looks at a signature, and this keeps it. Cost: an enrolled host can stop a delegate with an
unsigned record. A person then decides, and the record shows who submitted it.

**2027-01-02 (owner's decision of that date, as recommended).** Sections 3.1 to 3.4 stand as
written.

- **Every attempt with the same content is an author.** Otherwise a session can judge what
  it wrote. Cost: one missing session record of such an attempt, or one erased run record
  anywhere in the bundle, leaves the decision to a person.
- **Findings bar whatever acceptance they name.** Otherwise running `accept` again sets a
  finding aside. Cost: a wrong finding cannot be waived for a delegate, and any enrolled
  host can stop a delegate with one, signed or not.
- **What was recorded before the decided revision is the cell's word,** and each counted
  decision says so. The cell compares every author itself when the decision is made. Cost:
  a cell that has an earlier attempt in its record and fails to compare it is not caught
  here.
- **A record that came in after the admission makes it `not reproduced`.** A finding a
  month after a merge does not show that the cell recorded something wrong. Cost: a cell
  that enters a finding late gets this milder answer, which is no success and names the
  finding.

**2027-01-02 (drafting): an erasure after the admission excuses what it can explain.**
Without this an honest cell reads as having recorded something wrong as soon as somebody
has a record erased. Cost: a cell that recorded a wrong admission can hide the divergence
behind such an erasure. It gets `not reproduced` with the erased record named, never a
pass.

**2027-01-02 (implementation): what a record leaves open counts against the decision.**
An attempt's acceptance is replaced only by a signed one that its time and its number both
put later; otherwise anybody's unsigned record could take an author away. An acceptance
that names no tree, or findings whose acceptance cannot be read, are about the candidate
where the cell states no tree for the revision they were submitted for. An author whose
session record is unsigned has none that serves: `authoring-record-unsigned`. Cost: an
unclear record of an unrelated attempt can stop a delegate. A person then decides.

**2027-01-02 (implementation): of several later records, the one named is found by halving.**
Section 3.4 names one later record. The reader halves the list of them until it has one that
changes the answer, so a long list costs few evaluations. Cost: where more than one record
speaks against the admission, the one named is not always the first, and the answer does not
say that there are others.

## 6. Open for the owner

Nothing.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --lib every_author_
cargo test -p statecraft-envelope --locked --lib every_finding_
cargo test -p statecraft-envelope --locked --test decision_bundle same_tree_
```
