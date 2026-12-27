---
id: "199-erased-evidence-in-the-reader"
title: "The bundle reader judges erased evidence as the cell does"
status: approved
implementation: pending
created: "2026-12-26"
summary: >
  Amends specs 038, 049, 190 and 198. A hosted cell may erase the bytes or the claim
  of a revision's evidence. The cell then refuses the revision until the
  evidence is replaced, and no longer counts an approval that cited what was
  erased. The offline bundle reader knows neither rule, so it calls such an
  honest record diverged, or says it cannot reproduce it. This spec gives the
  reader and the dry-run both rules, for what was erased before the admission
  was recorded, and says how an admission recorded without them is reported. An
  admission that a later erased change request puts in doubt is reported as not
  reproduced, and no longer as diverged.
amends:
  - "038-hosted-client"
  - "049-admission-dry-run"
  - "190-delegated-bundle-reader"
  - "198-latest-decision-counts"
depends_on:
  - "005-acceptance-and-evidence"
  - "037-closed-admission-gate"
  - "038-hosted-client"
  - "049-admission-dry-run"
  - "161-admission-policy-v2"
  - "170-admission-policy-v3"
  - "184-delegated-decision-names-delegate"
  - "190-delegated-bundle-reader"
  - "198-latest-decision-counts"
obligations:
  - id: "R-1"
    kind: requirement
    text: "An artifact of the revision whose kept bytes, whose claim or whose verdict's claim is erased before the evaluation point supplies no verdict and no artifact type to the evaluation, and unless it is replaced the evaluation refuses with one incomplete-evidence reason, last, whose missing member names each such artifact in scope order as its evidence type followed by ': erased', or as 'evidence of unknown type: erased'."
    anchor: "3-2-erased-evidence-refuses"
  - id: "R-2"
    kind: requirement
    text: "Erased evidence is replaced only by an artifact of the same, known evidence type for the same revision whose entry comes after the first erasure of that evidence and before the evaluation point; the replacement is judged as any other artifact."
    anchor: "3-3-what-replaces-it"
  - id: "R-3"
    kind: requirement
    text: "Under every policy version an approval whose basis names an artifact attestation of the revision or a verdict on one, where that evidence is erased, or a policy evaluation of the revision whose claim is erased, before the evaluation point counts for nothing, direct or delegated, and ends no change request; a change request on such a basis cancels as before."
    anchor: "3-4-an-approval-on-an-erased-basis"
  - id: "R-4"
    kind: requirement
    text: "The evaluation point is the entry that issued the admission the bundle names, or the end of the bundle's entries where it names none; an erasure recorded after it changes nothing in sections 3.2 to 3.4."
    anchor: "3-1-the-evaluation-point"
  - id: "R-5"
    kind: requirement
    text: "Where the recorded decision and reasons are not those the rules give, but are exactly those given without sections 3.2 and 3.4, or with section 3.2 and without section 3.4, the admission is reported as not reproduced, naming the erased records; every other difference but that of R-6 is a divergence."
    anchor: "3-5-an-admission-recorded-without-the-rules"
  - id: "R-6"
    kind: requirement
    text: "Where a change request's claim is first erased after the evaluation point and the recorded decision and reasons are not those the rules give, but are exactly those given for some choice of who made each such change request, the admission is reported as not reproduced, naming each such change request; where no choice gives them it is a divergence, unless there are more choices than the reader tries (section 3.6), which it reports as not reproduced."
    anchor: "3-6-a-change-request-erased-afterwards"
  - id: "I-1"
    kind: invariant
    text: "Where nothing the revision's evidence or an approval's basis rests on is erased before the evaluation point, and no change request is erased after it, every answer of the reader and of the dry-run is that of today; no refusal code, policy member, digest or signed layout changes; and these rules end a refusal only where evidence that refused is erased and then replaced (section 3.3), or where an approval that itself refused rests on an erased basis (section 3.4)."
    anchor: "3-7-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "An erased passing artifact and an erased failing one, each alone, beside a passing artifact of its type received before the erasure, and beside one received after it; one of another type received after it; the bytes, the claim and the verdict's claim erased, each alone, and both claims together with and without the type in the signed attestation; a replacement that fails, and one that is itself erased; an approval on an erased verdict, on erased bytes, on the artifact attestation itself and on an erased evaluation, and one on another revision's erased evaluation, each with another approval remaining and with none; a person's approval on an erased basis between their change request and their delegate's approval; a change request on an erased basis; an erasure after the admission; an admission recorded without either rule, one recorded with section 3.2 only, and one that differs in another way too; a change request erased after an admission that counted another reviewer's approval, after a refusal, and after an admission no choice of its maker explains, and one erased before the admission; and the platform's shared vectors."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/admission.rs"
      - "crates/statecraft-envelope/src/bundle.rs"
      - "crates/statecraft-cli/src/hosted.rs"
---

# 199: The bundle reader judges erased evidence as the cell does

## 1. Purpose

A cell can erase the bytes or the claim of a record, and signs a tombstone that
says so. The signed envelopes stay. The platform's rules say what that does to
an admission recorded afterwards: erased evidence no longer speaks for the
revision and still refuses it (its spec 005, row R-28), and an approval given on
erased evidence no longer counts (its spec 004, B-15).

The offline reader has neither rule. Where only the bytes are erased it still
reads the verdict about them, so it calls the cell's refusal a divergence. Where
a claim is erased it stops with "not reproduced". An honest record then looks
wrong, or stays unchecked.

## 2. Territory

This spec establishes no file. The implementing change edits
`crates/statecraft-envelope/` (the evaluator's input and the bundle reader) and
`crates/statecraft-cli/` (the dry-run and what `hosted decision` prints), and
declares its additive `extends` edges there. A draft declares none.

It is built only after the platform's build of both rules has merged, with
vectors that both sides read.

## 3. Behavior

"Erased" means that a tombstone recorded by a verified entry of the bundle names
the object. A tombstone that no entry records still fails the bundle whole.

### 3.1 The evaluation point

An admission is judged by what was erased when it was recorded. The evaluation
point is the entry that issued the admission the bundle names. An erasure counts
in sections 3.2 to 3.4 only when the entry of its first tombstone comes before
that point. Where the bundle names no admission, the point is the end of its
entries.

An erasure after the point takes nothing from the recorded answer. Where only
bytes were erased, the evaluation is repeated as if they were there: it never
read them. Where a verdict's claim was erased, it cannot be repeated, and the
admission is not reproduced, as today.

The same holds where an erasure after the point took away what the rules below
need to read:

- what stated the type of erased evidence, or of an artifact that may have
  replaced it;
- the claim that alone named an artifact's kept bytes, while kept bytes that no
  record in the bundle still names were erased before the point. They may be
  that artifact's or another's.

### 3.2 Erased evidence refuses

The revision's evidence is each artifact attestation about it with the verdicts
on that artifact. It is erased when any of these is:

- the artifact's kept bytes, which its claim or its signed attestation names;
- the artifact's claim;
- the claim of a verdict on it.

Then:

1. No verdict on it is evaluated, and it does not satisfy a policy's
   requirement for an artifact of its type.
2. Unless section 3.3 says it is replaced, the admission refuses with
   `incomplete-evidence`, under every policy version and beside whatever else
   the policy finds.
3. That reason is given once and last. Its `missing` member holds one text for
   each such artifact, in the order of the scope: `<evidence type>: erased`, or
   `evidence of unknown type: erased`.

The type is read from the first of these that still states it: the artifact's
claim, its signed attestation, a verdict's claim. The attestation states it in
the text member `statecraft_evidence_type` of its signed `extra` map, and only
where the cell recorded it there, which it does not do for every artifact. The
words are compared byte for byte with the recorded admission, so they are fixed
here and in the platform's text.

A verdict about the revision itself, on no artifact, whose claim is erased
before the point leaves the admission not reproduced, as today.

### 3.3 What replaces it

Erased evidence is replaced by an artifact of the same evidence type, about the
same revision, whose entry comes after the first erasure of that evidence and
before the evaluation point. An artifact received earlier replaces nothing.

The replacement is judged as any other artifact and refuses if it fails. If it
is erased too, it is erased evidence of its own. Where the type is unknown,
nothing replaces it: whether another artifact is of the same type cannot be
told, and a guess would lift a refusal.

So evidence that refused can be erased and then replaced, and the refusal ends,
as it does in the cell. It stays visible: the attestation and the tombstone
remain in the bundle.

### 3.4 An approval on an erased basis

An approval's `basis` names the verdicts and the evaluation the reviewer saw.
The approval counts for nothing when one of them is:

- an artifact attestation of the revision, or a verdict on one, where that
  evidence is erased by section 3.2, replaced or not;
- a policy evaluation of the revision whose claim is erased.

This holds under every policy version, and for a delegated approval by that
approval's own basis. The approval stays in the report, marked as resting on an
erased basis.

It is no approval for any other check either. It ends no change request: a
person's approval on an erased basis does not free their delegates' approvals
(spec 198 section 3.7). Nor does it refuse: the submitter's own approval, where
the policy forbids one, no longer refuses once its basis is erased. A change
request on an erased basis cancels as before, since it only takes away.

A basis that names a record of another revision, or one the bundle does not
hold, is read as today.

### 3.5 An admission recorded without the rules

A cell may have recorded an admission after an erasure and before it had these
rules. Nothing signed says which release evaluated. So where the rules give
another answer than the one recorded, the reader evaluates twice more: without
both rules, and with section 3.2 but without section 3.4, since the cell gains
them in that order.

- If the recorded decision and reasons are exactly those of one of the two, the
  admission is **not reproduced**. The reason names the erased records and
  says that the admission was recorded without the rule for them.
- Otherwise it is a divergence, unless section 3.6 explains it.

"Not reproduced" is a finding with the exit it has today. It never reads as an
admission and does not say that the recorded one is sound: a cell that has the
rules and ignores them gets the same word, and gains nothing by it.

### 3.6 A change request erased afterwards

An erased change request cancels every earlier approval of the revision, since
nobody can tell who made it (spec 198 section 3.3). An admission recorded while
its claim could still be read cancelled only what its maker had approved or
granted. So an erasure after an honest `admit` that counted another reviewer's
approval makes the reader's answer a refusal.

This section applies where the first tombstone of a change request's claim is
recorded after the evaluation point, and the recorded answer is not the one the
rules give. Each such change request was made by someone: a reviewer or a
grantor of an earlier approval, or a person who had approved nothing.

- If the recorded decision and reasons are exactly those the rules give for some
  choice of who made each of them, the admission is **not reproduced**. The
  reason names each erased change request. Section 3.5's two further evaluations
  are tried with each choice too.
- Otherwise it is a divergence.

The choices multiply with the change requests and the reviewers. A reader may
stop after a fixed number, no lower than 20,000 for each evaluation. It then
reports the admission as not reproduced and says that there were too many.

A recorded answer that is the one the rules give is reproduced, as today. A
change request erased before the point still cancels every earlier approval, and
an `admit` over one is a divergence.

### 3.7 What does not change

- Every answer where nothing named in sections 3.2 and 3.4 is erased before the
  evaluation point and no change request is erased after it.
- An approval whose own claim is erased: spec 190 section 3.4 stands. An erased
  change request: spec 198 section 3.3 stands but for section 3.6.
- The policies, their digests, the refusal codes and every signed layout.
  `incomplete-evidence` exists.

### 3.8 The dry-run

`admission dry-run` takes the same inputs under the policy it is given, with the
same evaluation point, so a change of policy is the only difference between its
answer and the recorded one. A verdict's erased claim no longer stops it where
section 3.2 covers that evidence.

### 3.9 The vectors

These four files are read from `crates/statecraft-review/tests/vectors/` at
platform commit `59c79875ac141e8041c10858103a5aa26eacebe4` and copied unchanged:

| File | SHA-256 | Cases |
|---|---|---|
| `erased-evidence-bundles-v1.json` | `1098c6f5445d21cef1d81507ba106deb5dda15266ea1d0b389510bdd45f88b97` | 12 |
| `delegated-bundle-v1.json` | `bc9f8a2b3b7a9bf2cbe642ffd06d42c9535c79082a74354aeabf407914a3a28a` | 6 agree |
| `delegated-bundle-v1-divergences-1.json` | `45bf4a92eeac00dbc18bb21ab052b95399c195e981ab70ae561049df0455f5bd` | 18 diverge |
| `delegated-bundle-v1-divergences-2.json` | `822597c3e79436de904ed11dfd94007c26fe9bbaf6105ebd4dca34561b978f06` | 14 diverge |

The last three replace the two files that spec 190 section 3.1 pins. They hold
the same cases, and their artifact attestations now sign the evidence type. As
there, a later platform change to any of the four is a change to this spec.

The first states what the cell recorded, not what this reader must reproduce. It
reproduces every case but `verdict-claim-erased-after-the-admission`, which is
not reproduced by section 3.1.

## 4. Out of scope

- Who may erase, when, and the tombstone's shape. They are the platform's.
- Recording the evidence type in the signed attestation, which is the
  platform's change. Section 3.2 reads it.
- Correcting an admission recorded without the rules. The revision's next
  evaluation in the cell answers by them.

## 5. Resolved decisions

**2026-12-26 (owner's decision, "for decisions, proceed with recommended").** Two
recommendations are answered by it:

- The reader applies both rules only to erasures recorded before the admission.
  An admission recorded later than an erasure and before the cell had the rules
  reads "not reproduced", not diverged. Cost: such a record stays a finding until
  the cell evaluates the revision again.
- The cell records the evidence type in the signed attestation of new artifacts.
  An artifact whose attestation does not state it, such as one received before
  that, has an unknown type once both claims are erased, and nothing replaces
  it.

**2026-12-26 (drafting): how "recorded without the rules" is told.** By the
recorded answer itself (section 3.5), since no signed member names a release. A
cell between the platform's two changes has section 3.2 and not section 3.4, so
that answer is tried too; the opposite never exists.

**2026-12-26 (owner's decision, "Not reproduced"): a change request erased after
the admission.** Such an admission reads "not reproduced" and not diverged
(section 3.6), because the reviewer who asked for changes can no longer be told.
This amends spec 198 section 3.3 for that case alone. Cost: the reader calls an
`admit` that no honest cell recorded "not reproduced" too, where a choice of the
change request's maker would explain it. It never reads as an admission.

**2026-12-26 (drafting): a recorded refusal is read the same way.** A refusal
states how many approvals it had, and the erasure lowers that number, so an
honest one would read as diverged for the same reason.

**2026-12-26 (drafting): the platform's part is on its main branch.** It refuses
on erased evidence, leaves out an approval on an erased basis, and signs the
evidence type of a new artifact. Its recorded answers, in the first file of
section 3.9, agree with sections 3.1 to 3.4. No cell records a delegate's
approval yet, so that file has none, and section 3.4's rule for one is tested
here alone.

**2026-12-27 (building): four corrections, before any code of this spec is
merged.** They take effect with the owner's signature on the change that makes
them.

- Invariant I-1 ended with "no rule here turns a refusal into an admission".
  Sections 3.3 and 3.4 contradict that in two cases, and the cell answers as they
  do, so the invariant now names the two. No rule changes.
- Section 3.1 says what the reader answers when a later erasure took away the
  type or the name of the kept bytes. The text was silent. Any other answer would
  be a guess: an honest refusal would read as diverged, or a wrong `admit` as
  reproduced. An artifact whose signed attestation names its kept bytes is not
  affected.
- Section 3.6 and R-6 bound the search. Cost: a revision with that many erased change
  requests and reviewers reads "not reproduced" where it may be a divergence.
- Sections 3.3 and 3.4 state the consequence for a refusal in words.

## 6. Open for the owner

Nothing is open.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --test decision_bundle erased_evidence_
cargo test -p statecraft-envelope --locked --test decision_bundle erased_basis_
cargo test -p statecraft-envelope --locked --test decision_bundle erased_later_
cargo test -p statecraft-envelope --locked --test admission_differential
cargo test -p statecraft-cli --locked --test admission_dry_run erased_
```
