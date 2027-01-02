---
id: "222-a-replaced-acceptance-keeps-its-author"
title: "An attempt stays an author of every content it has an acceptance of, also after a later acceptance replaced that one"
status: approved
implementation: in-progress
created: "2027-01-02"
summary: >
  Amends spec 219 section 3.1, which takes an attempt's last acceptance as the
  one that says what it wrote. Every acceptance of the candidate's tree now
  makes its attempt an author, in force or replaced. An attempt is one host's,
  and only the same host's later acceptance replaces one. A lost
  `attempt-session` record that nothing shows to be an author's no longer
  leaves a decision uncounted. A record signed by the keys of two hosts is
  nobody's, which amends spec 204 section 3.5. Spec 218 reads attempts the same way. Amends spec
  179 section 3.2: no delegated decision counts before this is built.
amends:
  - "179-delegation-chain-root"
  - "204-host-key-enrolled-by-act"
  - "218-who-wrote-a-delegated-change"
  - "219-every-author-and-every-finding"
extends:
  # Sections 3.1 to 3.4 in the evaluator, the bundle's reader and the gate's.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  # The expected host of the hosted client's test, which reads the same fixture.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "082-judges-and-decision"
  - "170-admission-policy-v3"
  - "179-delegation-chain-root"
  - "204-host-key-enrolled-by-act"
  - "218-who-wrote-a-delegated-change"
  - "219-every-author-and-every-finding"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Every attempt with an acceptance of the candidate's tree, format included, is an author of it, whatever the acceptance's word and whether it is in force or a later one replaced it; an attempt whose acceptance in force names no tree is one where that was submitted for a revision of the candidate's tree; R-1 of spec 219 is read with these authors."
    anchor: "3-1-every-acceptance-of-the-content"
  - id: "R-2"
    kind: requirement
    text: "An attempt is one host's: records with the same run and attempt that another host signed are another attempt's, in the reader and in the gate of spec 218; an attempt's acceptance in force is the one with the highest number in its id among those that its host alone signed, and only such a one replaces another; where section 3.2 leaves open which is last, none is in force and none is replaced; the deciding attempt is compared with the authors by run and attempt alone, whatever host either names."
    anchor: "3-2-whose-attempt-and-which-acceptance-is-in-force"
  - id: "R-3"
    kind: requirement
    text: "A replaced acceptance makes an author and nothing else: no decision rests on it, and no judge record counts for a decision by naming it."
    anchor: "3-3-what-a-replaced-acceptance-does-not-do"
  - id: "R-4"
    kind: requirement
    text: "A run record that is erased or does not read leaves every delegated decision of the bundle uncounted as spec 219 section 3.3 has it, except one that what is left shows to be an `attempt-session` record and does not show to be an author's."
    anchor: "3-4-a-record-that-is-lost"
  - id: "R-5"
    kind: requirement
    text: "As evidence for a delegated decision, a record's signer is the one host whose qualifying keys signed it, asked of every signature line and not of the best one alone; where the qualifying keys of two hosts signed it, it is signed by nobody, whichever line stands first, and such an acceptance is not passed over beside a signed one with the same run and attempt; for an attempt that either host has with its run and attempt it replaces none, and none is in force unless its number is lower than that of the attempt's last one."
    anchor: "3-2-whose-attempt-and-which-acceptance-is-in-force"
  - id: "R-6"
    kind: requirement
    text: "The hold of spec 179 section 3.2 stands until R-1 to R-5 are built: no build counts a delegated decision before, whatever else that section asks for is there."
    anchor: "3-5-before-any-delegated-decision-counts"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.7's table gives the result that row names, over bundles made with throwaway keys."
    anchor: "3-7-scenarios"
    inputs:
      - "crates/statecraft-envelope/src/bundle/evidence.rs"
      - "crates/statecraft-envelope/tests/decision_bundle.rs"
      - "crates/statecraft-envelope/tests/delegated_act.rs"
---

# 222: A replaced acceptance keeps its author

## 1. Purpose

Spec 219 compares a delegated decision's judges with every attempt that wrote the decided
content. It takes an attempt's last acceptance as the one that says what it wrote. That is
too narrow. An attempt can be accepted more than once: after it went on to other content,
or again with the word `no-acceptance` and no candidate, for instance because its contract
has moved since. What it wrote before stays its work, and its session is no independent
judge of it.

The cell, the reader and the gate also have to name the same authors. Platform spec 021
section 3.7 says how the cell does it, and this text follows it.

No delegated decision counts in any release.

## 2. Territory

This spec establishes no file. The implementing change edits the bundle reader and
the gate's reader in `crates/statecraft-envelope/` and declares its `extends` edge there. This text declares
none.

## 3. Behavior

### 3.1 Every acceptance of the content

> Every attempt with an acceptance of the candidate's tree is an author, whatever the
> acceptance's word and whether it is in force or a later one replaced it.

This replaces the first sentence of spec 219 section 3.1, and the sentences there and in its
section 4 that let only the last acceptance count. What that section asks of an author holds
for each of them: its session is read from its own `attempt-session` record, no judge the
decision counts on is of that session, for a critical kind none is from its host, and the
deciding attempt is none of them.

**An acceptance that names no tree** makes its attempt an author only while it is in force,
and where it was submitted for a revision of the candidate's tree.

**An acceptance without a host's verifying signature** shows no host, so it makes no author.
Where it names the candidate's tree, or names none and was submitted for a revision of it,
the decision counts as none, `authoring-record-unsigned`, unless a signed acceptance with
the same run and attempt makes an author. One that two hosts signed has no such exception,
since it may be the work of either.

### 3.2 Whose attempt, and which acceptance is in force

- **An attempt is one host's.** Where two hosts signed records with the same run and attempt,
  these are two attempts. Each makes an author by its own content, and the session of each is
  read from the records its own host signed. The attempt a registration names is the one of
  the host it names.
- **A record that two hosts' keys signed is signed by nobody,** whichever line stands first.
  Otherwise a second host's line could take an acceptance from the attempt that wrote it, and
  nothing would say so. Every line whose key qualifies (spec 170 section 3.4 rule 4, spec 204
  section 3.5) is asked. Spec 204 section 3.4 answers with the best line, and keeps doing so
  for what `hosted decision` reports; its section 3.5 no longer rests on that one line. Lines
  of one host, by one key or by two, are that host's.
- **In force** is an attempt's last acceptance that its host alone signed. One without a
  verifying signature, or that only another host signed, changes nothing for the attempt.
- **The number in its id says which is last.** The host counts it up within the run. Neither
  the order of arrival at the cell nor the record's own time is read for it.
- **Two that share the highest number** and differ leave open which is last. Then none of that
  attempt is in force, and no decision rests on either. Each that names the candidate's tree
  makes an author, and so does one that names no tree and was submitted for a revision of it.
- **One without a number** leaves it open too. While an attempt has one, whether its host alone
  or a second host too signed it, none of its acceptances is in force, and none counts as
  replaced for section 3.1.
- **One that the keys of two hosts signed** is asked of the attempt that each of these hosts has
  with its run and attempt. Where its number is not lower than that of such an attempt's last
  one, none of that attempt is in force, and no decision rests on one. It takes no author away:
  for section 3.1 it replaces none. An attempt of a host that did not sign it is not touched.

**The deciding attempt is compared by run and attempt alone,** whatever host either names.
This is stricter than the definition above, and the cell does the same.

Spec 218 reads attempts in the same way: what its section 3.1 asks of an author's two records
is asked for each host's attempt. An item of that bundle has one signature line, so the gate
sees two hosts only where the record stands in two items. It then takes them as two attempts
and asks both for their records. The cell makes no bundle where two hosts signed a record
that belongs in it.

### 3.3 What a replaced acceptance does not do

- **No decision rests on it.** The acceptance a decision rests on is the one in force of the
  attempt the registration names, and it reads `accepted` (spec 170 section 3.4).
- **No judge record counts by it.** `no-findings` counts only where it names the acceptance
  in force. `findings` about the content bar whatever acceptance they name (spec 219
  section 3.2).

### 3.4 A record that is lost

Spec 219 section 3.3 stands: a run record that is erased or cannot be read leaves every
delegated decision of the bundle uncounted, a replaced acceptance included. Nobody can then
say whose work it named, or that it held no `findings`.

One case is taken out. Where what is left of the record shows that it is an `attempt-session`
record, it is no acceptance and no judge's. It then counts against a decision only where what
is left also shows that it was an author's. What is left is the claim the cell wrote when it took the record in,
so this is the cell's word. It is read only where the record's own bytes are lost. An author that has no other such record has none,
and the decision counts as none, `authoring-session-unrecorded`.

A deletion on the platform can remove a run record after a delegated admission. The reader
then answers `not reproduced` where spec 219 section 3.4 can explain the difference by what
was erased, and otherwise `diverged`, although the admission was honest. What the deletion
leaves to show the record's kind decides how often that happens.

### 3.5 Before any delegated decision counts

Spec 179 section 3.2 holds every delegated decision uncounted until the platform's record of
the chain's root can be read. This adds a second condition to that hold:

> The hold is not lifted before sections 3.1 to 3.4 of this spec are approved and built.

### 3.6 What does not change

Every decision without a delegation, every other rule of specs 218 and 219, and the bundles'
forms.

**One sentence of spec 218 section 3.6 is corrected.** It says that the cell makes no bundle
where an acceptance of the content has no host signature. The cell makes none only where no
signed acceptance with the same run and attempt makes an author (platform spec 021 section
3.7). That section also says which record the bundle holds for an author whose acceptance was
replaced, and that an act citing a replaced one gets no bundle, since the gate cannot see
that it was.

### 3.7 Scenarios

Every other condition of spec 170 holds in each row. "The other attempt" has an acceptance of
the candidate's tree and an `attempt-session` record, and is not the one the registration
names.

| The bundle | The decision |
|---|---|
| The other attempt's later acceptance names other content, the judge in its session | none, `same-session` |
| Its later acceptance names no tree and was submitted for its base, the judge in its session | none, `same-session` |
| Either of the two, and the judge in a third session | counts |
| Either of the two, a critical kind, and the judge from its host | none, `judge-from-authoring-host` |
| Either of the two, and it is the deciding attempt | none, `authoring-attempt` |
| Either of the two, and it has no `attempt-session` record | none, `authoring-session-unrecorded` |
| Its replaced acceptance cannot be read | none |
| An attempt's replaced acceptance names no tree and was submitted for a revision of this tree, and its last one names other content | it is no author |
| The attempt the registration names was accepted again without a candidate | none, as today: no acceptance in force reads `accepted` |
| `no-findings` that names a replaced acceptance, and no other judge | none, as today |
| Every acceptance of the other attempt names other content | it is no author |
| The deciding attempt has the run and attempt of an author, and names another host | none, `authoring-attempt` |
| Two hosts signed acceptances of this tree with the same run and attempt, the judge in the session of either | none, `same-session` |
| The other attempt's acceptance of this tree, and another host's later one with the same run and attempt that names other content, the judge in its session | none, `same-session` |
| The same, where the later one is its own host's and unsigned | none, `same-session` |
| Two hosts' keys signed the other attempt's acceptance of this tree, in either order, the judge in any session | none, `authoring-record-unsigned` |
| The same, and the other attempt has a signed acceptance of this tree too | none, `authoring-record-unsigned` |
| The other attempt's acceptance of this tree, and a later one of other content that two hosts' keys signed | it stays an author |
| The other attempt's last acceptance names no tree and was submitted for a revision of this tree, and its host and another signed a later one of other content, the judge in its session | none, `same-session` |
| The same, where the later one is its own host's, and one more has no number, signed by its host alone or by two | none, `same-session` |
| The attempt the registration names has a later acceptance of other content that its host and another signed | none: no acceptance is in force |
| The same, where that acceptance has a lower number | counts |
| The same, where it is a later one that two other hosts signed | counts |
| The attempt the registration names has an acceptance without a number, alone or beside others, signed by its host alone or by two | none: no acceptance is in force |
| The same two signatures on an author's `attempt-session` record | none, `authoring-record-unsigned` |
| The same two signatures on the judge's `no-findings` | none, `evidence-unsigned` |
| The same two signatures on `findings` about this tree | none, `judge-findings` |
| Two signature lines of one host on every record | counts |
| The other attempt's only acceptance is unsigned and names this tree | none, `authoring-record-unsigned` |
| The same, and a signed one with the same run and attempt names this tree too, the judge in a third session | counts |
| The attempt the registration names has two acceptances in an order that their times contradict, the later number `accepted` | counts |
| The same, where the two share one number and differ | none |
| The other attempt has two signed acceptances that share its highest number, one of other content and one without a tree that was submitted for a revision of this tree, the judge in its session | none, `same-session` |
| A lost record that is shown to be an `attempt-session` record and not whose, every author with one of its own | counts |
| The same, shown to be an author's | none |
| A lost record that is not shown to be one | none |

## 4. Out of scope

- An attempt that wrote this content and has no acceptance that names it. It is not compared.
- A replaced acceptance that names a candidate and no tree, because the host could not read
  that commit's tree. Its attempt is not compared by it.
- A lost `attempt-session` record of an author that has another one, where nothing left shows
  whose it was: a judge in the session it named is not found out.
- A second host's signature line that is lost, or that the gate was not handed.
- What was recorded before the decided revision (spec 219 section 3.3): a replaced acceptance
  from then is the cell's to compare, like any other.

## 5. Resolved decisions

**2027-01-02 (drafting): what an attempt wrote stays its work.** A later acceptance says what
the attempt hands in now. It does not say that somebody else wrote the earlier content.
Cost: an attempt that went on can no longer judge what it handed in before, and one missing
session record of such an attempt leaves the decision to a person.

**2027-01-02 (drafting): the number alone says which acceptance is last.** The cell orders by it
(platform spec 021 section 3.7), and a second measure could leave a decision uncounted that
the cell recorded rightly, so that an honest admission would read as diverged. Cost: a host
whose numbers went wrong is not noticed by its clock.

**2027-01-02 (drafting): two acceptances with one number leave it open.** A host counts up, so
this does not arise in one undamaged record. Cost: where it does, a person decides.

**2027-01-02 (drafting): the deciding attempt is compared without its host.** A run's record
that was copied to a second computer and carried on there has the same run and attempt, and
its author is not to decide on its own work. Cost: where two computers' runs have the same
name by chance, a person decides.

**2027-01-02 (drafting): two hosts' signatures make a record nobody's.** To take the first
line, or the better one, would let the order of two lines say who wrote the content. Cost: any
enrolled host can stop delegates on a content by signing its acceptance. It can do that with
an unsigned record already, and a person then decides.

**2027-01-02 (drafting): a later acceptance that two hosts signed puts none in force.** Passed
over, it would let a decision rest on an acceptance that its own host has replaced. Taken as
the last one, it would let a second host say that an author is none. So it does neither. Cost:
an enrolled host that adds its signature to another host's acceptance stops that attempt from
being cited. It can only cause refusals, and a person then decides.

**2027-01-02 (drafting): a lost `attempt-session` record that nobody can place stops nothing.**
It is submitted for the commit the attempt started from, so it can be of any attempt. Cost:
section 4's case of an author with two sessions; and a broken cell could say of a lost
acceptance, or of a lost finding, that it was such a record, and the decision would count.

**2027-01-02 (drafting): a replaced acceptance without a tree makes no author.** A record that
names no candidate is submitted for the commit the attempt started from, so it shows what the
attempt built on and not what it wrote. In force it still counts, since nothing later says
what the attempt handed in. Cost: section 4's case of a tree the host could not read.

**2027-01-02 (drafting): the condition stands beside the hold.** Spec 179 names what has to be
there before a delegated decision counts, so the one who lifts the hold reads it there.
Cost: the hold waits for two things instead of one.

**2027-01-02 (implementation): each row of section 3.7 is shown over a whole bundle.** A function
that reads the records can be right and still be asked wrongly. Cost: the tests' root set enrols a
third host for the row where two other hosts signed.

## 6. Open for the owner

Nothing.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --lib every_author_
cargo test -p statecraft-envelope --locked --test decision_bundle replaced_author_
cargo test -p statecraft-envelope --locked --test delegated_act author_
```
