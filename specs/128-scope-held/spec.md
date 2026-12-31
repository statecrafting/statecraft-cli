---
id: "128-scope-held"
title: "A candidate that changes a path outside its spec's territory goes to a person"
status: approved
implementation: complete
created: "2026-12-05"
summary: >
  Amends specs 005 and 082, in the manner of spec 105, and covers the canvas
  Review row "Scope held". At acceptance every path the candidate adds,
  modifies or removes is classed against the ownership the base's committed
  index records, in draft 120's words: own, shared-output, other-spec or
  unclaimed. An other-spec path, and an unclaimed path the candidate's own
  spec does not claim, is an authority change: acceptance withholds the
  receipt, the path is listed in authorityPaths, no policy lands it, and a
  person decides. Ownership that cannot be read is never reported as held.
  The acceptance record carries the classification as a new scope member,
  and review show passes it through.
amends:
  - "005-acceptance-and-evidence"
  - "082-judges-and-decision"
extends:
  # The classes, what they do, and the reading of the owners' answer.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-acceptance/" }, nature: additive }
  # `accept` observes the paths and asks for the owners; `review show` prints the line.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # The acceptance record's `scope` member.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
depends_on:
  - "001-boundaries-and-authority"
  - "003-work-and-run-semantics"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "063-land-verbs"
  - "081-base-ignored-paths-outside-the-candidate"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "085-delivery-completes-the-spec"
  - "105-cross-spec-edit-held"
obligations:
  - id: "R-1"
    kind: requirement
    text: "accept reads the owners of every path the candidate's diff against the attempt's base adds, modifies or removes, with rename detection off, from one spec-spine scope evaluate over an export of the base commit, run with the binary spec 005 section 3.3.1 rule 2 resolves; it reads each entry's owners and no finding."
    anchor: "3-3-owners-at-the-base"
  - id: "R-2"
    kind: requirement
    text: "Each changed path takes the first class that applies: own (its owners include the run's spec, or it is that spec's spec.md), shared-output (a generated entry of the base's landing policy declares it), other-spec (other specs own it, or it is another existing spec's spec.md), unclaimed (otherwise); an unclaimed path whose owners at the candidate include the run's spec is marked claimedByCandidate."
    anchor: "3-4-the-classes"
  - id: "R-3"
    kind: requirement
    text: "A candidate with any other-spec path, or any unclaimed path not marked claimedByCandidate, is an authority change: it is not accepted on its own suite, its reason is authority-change, its note names each such path and class, and each is listed in authorityPaths."
    anchor: "3-5-what-each-class-does"
  - id: "R-4"
    kind: requirement
    text: "When the owners cannot be read (no export, no answer, a refused or stale index, an unread schema, an entry missing for a changed path, the landing policy unreadable at the base), the scope verdict is unknown with the reason and the answering spec-spine version, and acceptance is refused authority-change as spec 005 section 3.3.3 refuses an absent report."
    anchor: "3-5-what-each-class-does"
  - id: "R-5"
    kind: requirement
    text: "The acceptance record gains a scope member holding the verdict (held, strayed or unknown), the base commit, the index hash, the spec-spine version, the shared-output patterns or not-declared, and every changed path with its change, class, owners and claimedByCandidate; review show --json carries it under acceptance, and its human output prints one Scope line."
    anchor: "3-6-what-is-recorded-and-shown"
  - id: "I-1"
    kind: invariant
    text: "No acceptance that spec 005 and spec 105 would refuse is accepted because of this rule; review show's next and nextReason sets, the policy's conditions and every exit code are unchanged; an acceptance record without the scope member reads scope not-recorded and never held."
    anchor: "3-7-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Over a fixture corpus: a candidate inside its own territory, with derived shards declared generated, is accepted with scope held; a candidate that edits a file only another spec owns, one that adds an unclaimed document, one that removes another spec's file and one that adds a new spec.md are each accepted as failed, authority-change, with the path in authorityPaths and review show answering operator, authority-change; a file the candidate's own spec.md claims is marked claimedByCandidate and the claim edit is held by the delta report's authority class; a stale base index reads unknown and is refused; a record written before this spec reads not-recorded."
    anchor: "3-10-observable-negative-cases"
    inputs:
      - "crates/statecraft-acceptance/src/authority.rs"
      - "crates/statecraft-cli/src/accept.rs"
      - "crates/statecraft-cli/src/decision.rs"
      - "crates/statecraft-run/src/review.rs"
---

# 128: A candidate that changes a path outside its spec's territory goes to a person

## 1. Purpose

The canvas Review screen has a row **"Scope held"**: did the candidate stay
inside the territory of the spec its work order builds. Nothing answers it.

`crates/statecraft-acceptance/src/delta.rs` reads spec-spine's change
classes and maps them onto the members of the authority set (spec 005
section 3.3.2). It never compares a changed path with the work order's
spec's territory: a source file that only spec 063 owns arrives as
`implementation`, which is no member, so a work order for any other spec can
change it and be accepted, judged and landed by policy. Spec 105 closed one
shape of this, another spec's `spec.md`, and only that shape. Spec-spine's
coupling gate refuses a changed path whose owning spec is not edited in the
same change, but it answers in CI after the pull request is open, and the
repository's coverage gate refuses an unclaimed source file but not an
unclaimed lockfile or document.

Draft 120 (parallel lanes) section 3.6 defines a scope compare report for a
lane and, in its open item 5, recommends that "Scope held" be an amendment of
specs 005 and 082 shaped like spec 105. This spec is that amendment. It uses
draft 120's class words so that a lane's report and an acceptance agree on
what a path is.

## 2. Territory

No file is claimed and no `extends` edge is declared: a draft that declared
one would make the gate refuse every change to that crate until ratification
(spec 102 section 2, followed by drafts 120 and 122). The implementing pull
request declares these edges:

- `crates/statecraft-acceptance/` (spec 005): the pure classification and
  the holding of a verdict, beside `authority::holding_other_spec_texts`.
- `crates/statecraft-cli/` (spec 006): `accept` obtains the base export's
  ownership, the candidate's and the landing policy; `review show` prints the
  Scope line.
- `crates/statecraft-run/` (spec 003): the `scope` member of the acceptance
  record (`review.rs`, where `authority_paths` lives today).

## 3. Behavior

### 3.1 Where the rule runs

The rule runs in `accept`, after the suite has run and beside the reading of
the delta report and spec 105's rule, and nowhere else. Reasons, each a
constraint the corpus already states:

1. Spec 001 section 3.5 rule 1 reads the authority set at the trusted base.
   `accept` already holds that base, an export of it (spec 004 section 3.18
   rule 4) and the candidate commit (spec 084); review does not.
2. Spec 082 section 3.7 already keeps a candidate whose acceptance record
   lists an authority-set path from being landed by policy. Reusing that
   route adds no policy condition, no `nextReason` and no decision word
   (spec 105 section 5 made the same choice).
3. A judge is advisory and may miss a path; acceptance is the deterministic
   step. Holding at acceptance also keeps `accept` from calling an
   out-of-scope candidate `accepted`, the false statement spec 105 set out to
   remove.

### 3.2 The changed paths

The changed paths are those `git diff --no-ext-diff --no-textconv
--no-renames --name-status <base>..<candidate>` lists in the target, with
their status `added`, `modified` or `removed`. Rename detection is off, so a
moved file is its removal plus its addition and both are classed. What the
candidate holds is unchanged: spec 084's commit, with spec 081's exclusions
already applied.

### 3.3 Owners at the base

`accept` asks spec-spine once, over the export of the base it already holds:

```
spec-spine scope evaluate --repo <base export> --scope - --json
```

with the scope document `{"id": "<run>/<attempt>", "ownSpec": "<run's spec
id>", "mutable": [<every changed path>]}`. The binary is the one spec 005
section 3.3.1 rule 2 resolves for the delta report, never the candidate's.

- Spec-spine spec 108 section 3.2 resolves each entry's owners by the
  function `index owner` and `couple` share, so these owners are the ones
  draft 120 section 3.6 reads with `index owner`.
- Section 3.4 of that spec refuses an index that does not match the tree,
  which is what makes the answer an answer about the base.
- Only each entry's `owners` and the document's `indexHash` are read. The
  findings are not: `S-002` is raised when any owner other than `ownSpec`
  exists, even when `ownSpec` owns the path too (measured below), so it
  cannot stand for "outside the territory".

Measured on 2026-12-05 with the pinned 0.32.0, in this repository at
`555382e9b` and over a `git archive` of it with no `.git`: the verb answers
over an export; `crates/statecraft-acceptance/src/authority.rs` lists
fourteen owners including `105-cross-spec-edit-held` and still carries
`S-002`; `Cargo.lock`, `README.md`, every `specs/<id>/spec.md` tried and a
shard under `.statecraft/derived/` have no owners.

The same document, evaluated over an export of the candidate commit, gives
the candidate's own owners. They are read for one purpose only, the mark of
section 3.4, and never to choose a class.

### 3.4 The classes

Each changed path takes the first class that applies. The words and their
order are draft 120 section 3.6's, without its `other-lane`: acceptance reads
no lane, and a path draft 120 would call `other-lane` is classed here by its
ownership alone.

| Class | When |
|---|---|
| `own` | Its owners include the run's spec, or it is that spec's `spec.md` (the directory matched as spec 105 section 3.1 rule 3 matches it). |
| `shared-output` | A `generated` entry of the landing policy (spec 063 section 3.1) declares it, read from `.statecraft/environment.json` at the base with `git show` and matched as `land restack` matches it, through git's `:(glob)` pathspec. |
| `other-spec` | Its owners are other specs only; or it is the existing `spec.md` of another spec, which spec 105 section 3.1 calls an other spec text, and that spec is named as its owner. |
| `unclaimed` | None of the above. |

An `unclaimed` path whose owners at the candidate include the run's spec is
reported with `claimedByCandidate: true` and keeps its class, as draft 120
section 3.6 reports it.

A repository whose base declares no `landing.generated` has no shared
output; the record says `not-declared` and its derived shards read
`unclaimed`.

### 3.5 What each class does

| Class | At acceptance |
|---|---|
| `own` | Nothing. |
| `shared-output` | Nothing. |
| `other-spec` | Held: an authority change, to a person. |
| `unclaimed`, `claimedByCandidate` | Not held by this rule. |
| `unclaimed`, otherwise | Held: an authority change, to a person. |

The verdict is `held` when no path is held, `strayed` when one is, and
`unknown` when the owners cannot be read: no export, no answer from the verb,
a refused or stale index, a schema this build does not read, an entry missing
for a changed path, or a landing policy at the base that does not parse.
`unknown` is never reported as `held`.

A `strayed` or `unknown` verdict makes the acceptance an authority change
exactly as spec 105 does: no receipt is minted, the acceptance reads
`failed`, `authority-change`, and the note is kept and extended. For
`strayed` the note names each held path with its class and owners; for
`unknown` it names the reason and the spec-spine version that answered, and
asserts nothing about what a release carries (spec 005 section 3.3.3). Each
held path is added to `authorityPaths`; an `unknown` verdict adds none,
because nothing is known about any path.

Why `claimedByCandidate` is not held: the only way the run's own spec comes
to claim a path is an edit of that spec's `establishes` or `extends`, which
the delta report classes `authority` and spec 005 section 3.3.2 already
holds as the policy member (spec 085 section 4 records this for a new
crate). Holding the file as well would count one decision twice. The mark
never turns an `other-spec` path into anything else, because classes are
read at the base.

### 3.6 What is recorded and shown

The acceptance record of spec 082 section 3.5 gains one member, `scope`:

| Member | Holds |
|---|---|
| `verdict` | `held`, `strayed` or `unknown`. |
| `reason` | Present when `unknown`: what was asked for and what came back. |
| `base` | The base commit the owners were read at. |
| `indexHash` | The base's `indexHash` as the verb returned it. |
| `specSpine` | The version that answered. |
| `sharedOutputs` | The `generated` patterns read at the base, or `not-declared`. |
| `paths` | Per changed path: `path`, `change`, `class`, `owners`, and `claimedByCandidate` when true. Sorted by path. |

An `accept` that ends before the suite ran records no `scope` member, nor does a record written before this spec; both read
`not-recorded`.

`review show --json` carries the member verbatim as `acceptance.scope`.
The human output prints one line, the canvas row:

```
Scope: held (12 own, 3 shared-output)
Scope: strayed: other-spec crates/statecraft-land/src/restack.rs (063); unclaimed docs/notes.md
Scope: unknown: the base index is stale (spec-spine 0.32.0)
Scope: not recorded
```

### 3.7 What does not change

- `review show`'s `next` stays `operator` and `nextReason` stays
  `authority-change` (spec 083's closed set) for a held candidate; the
  `scope` member says which rule held it. The loop driver stops there, as
  spec 083 section 3 already requires for an authority change.
- Spec 082 section 3.7's conditions and every exit code of section 3.11.
- `review land` still requires an acceptance that reads `accepted`; a person
  who decides a strayed candidate should land does so by hand or starts a new
  run, as spec 083 already says of an authority change.
- Spec 105's rule stands. Its paths are a subset of `other-spec`; a path
  both rules hold is listed once. Spec 105 section 3.1 left a `spec.md` the
  candidate adds unheld by its rule; under this rule such a path is
  `unclaimed` and is held, so a builder that adds a spec goes to a person.

### 3.8 Spec 085: delivery completes the spec

Delivery completes a spec only for an acceptance in force that reads
`accepted` (spec 085 section 3.3). A strayed or unknown candidate is never
accepted, so it is never delivered or completed by that route; its sentence
"an accepted candidate touches no authority-set path" now also means that
the candidate stayed in its territory. The completion commit of spec 085
section 3.4 is written by `land open` after acceptance, is not a candidate,
and is not judged by this rule; that section's own bound (`out-of-bounds`)
is what limits it.

### 3.9 Spec-spine 219: planned territory

Spec-spine 219 ("Writing planned territory is not an authority change") is
`draft`, `pending`, at spec-spine `a5822807` (read 2026-12-05). This spec
neither depends on it nor waits for it.

- **Before it is in the pin.** A planned unit contributes no owner (its spec
  063 section 3.2), so a file written under the run's spec's planned unit
  reads `unclaimed` at the base. When the candidate drops the flag, the
  candidate's owners include the run's spec and the path is
  `claimedByCandidate`; the flag edit itself is `authority` and is held by
  spec 005 section 3.3.2. The outcome is today's: a person delivers it.
- **Once a release carrying it is pinned.** Its R-5 has `scope evaluate`
  report a path's planners beside its owners. This rule then reads the run's
  spec among a path's planners at the base as `own`, which is reading
  spec-spine's answer and not computing one. Whether spec 005 section 3.3.2
  reads 219's `fulfilled` class as no member is a separate amendment made
  with that pin move: today `delta.rs` would read the unknown token as an
  absence and refuse.

### 3.10 Observable negative cases

| Case | Required behavior |
|---|---|
| A candidate edits a file only another spec owns, and the run's spec has no edge on it | Accepted as failed, `authority-change`; the path in `authorityPaths` as `other-spec`; `review show` answers `operator`, `authority-change`, `Scope: strayed`. |
| A candidate edits a file another spec establishes and the run's spec extends | `own`; not held by this rule. |
| A candidate adds `docs/notes.md`, owned by no spec | `unclaimed`; held. |
| A candidate adds `specs/999-new/spec.md` | `unclaimed`; held. |
| A candidate changes only derived shards beside its own spec and code | `shared-output` with this repository's `landing.generated`; `held`. |
| The same candidate in a repository whose base declares no `generated` | Its shards are `unclaimed`; `strayed`, `sharedOutputs: not-declared`. |
| A candidate adds a crate and its own spec's `establishes` edge | The files are `unclaimed`, `claimedByCandidate`; the spec edit is held by the delta report's `authority` class. |
| A candidate edits `generated` in its own `environment.json` | Patterns are read at the base, so its paths are classed by the base's declaration; the edit is also an authority-set path (spec 005 case 3). |
| The base index is stale, or the verb is absent from the resolved binary | `unknown`, refused `authority-change`, the reason and the version named. |
| An acceptance record written before this spec | `scope` reads `not-recorded`. |

## 4. Out of scope

- Lanes, `other-lane` and collisions between attempts: draft 120.
- What a candidate may change inside its own `spec.md`: spec 085 section
  3.1 and spec 105 section 4.
- A way for an operator to land an authority change through `review land`,
  or a signed human release of one: section 5, 2026-12-09.
- Any declared work scope: the scope document here is built from the diff,
  so it declares nothing and clears nothing (spec-spine 108 section 3.7).
- A target whose spec-spine configuration puts specs under another root.
- The hub and the phone's view of this row: they read the record.

## 5. Resolved decisions

**2026-12-05: acceptance, not review.** Section 3.1.

**2026-12-05: `scope evaluate`, not `index owner` per path.** One process
for every path, the freshness refusal of spec-spine 108 section 3.4, an
`indexHash` to record, and the planners spec-spine 219 adds. Both verbs use
one owner function, so draft 120's classes and these agree.

**2026-12-05: owners, not findings.** Section 3.3.

**2026-12-05: another spec's text is `other-spec`.** `index owner` names no
owner for any `spec.md`, so draft 120's table read literally puts another
spec's text under `unclaimed`. Spec 105 already reads it as that spec's
territory, and either class gives the verdict `strayed`; this spec names the
owner so a person sees whose text it is.

**2026-12-05: the policy member, not a new member.** A held path is read as
spec 001 section 3.5's policy member: the ownership edges at the base that
decide which spec governs a unit, the member the delta report's `authority`
class witnesses. A change to a unit the run's spec does not govern is a
change under authority the work order was not given. Nothing is added to
that set, and as with spec 105 this is a membership answer over spec-spine's
owners, not a classifier.

**2026-12-05: `unknown` refuses.** Spec 005 section 3.3.3: refusing without
an answer is available, classifying without one is not.

**2026-12-05: one reason word.** A held candidate reads `authority-change`,
as spec 105's does, and the record's `scope` member distinguishes it. A new
`nextReason` would amend spec 083 for no change in what the driver does.

**2026-12-05: shared outputs come from the base's landing policy only.**
Spec-spine's `derived` class is not read as shared output, so the two
reports draft 120 and this spec produce stay one table.

**2026-12-05: the decision words are spec 082's.** `land` and `hold`, as in
spec 082; nothing here maps them onto the platform's approve and
request-changes (platform spec 005), which is the platform hub's question.

**2026-12-09: the classes are one table with draft 120.** The owner took the
recommendation: section 3.4 is the shared table, and draft 120 reads its
`other-spec` row for another spec's text and `scope evaluate` as its read,
so a lane's report and its acceptance cannot disagree.

**2026-12-09: `unknown` refuses.** The owner took the recommendation, as the
2026-12-05 entry above records it. The cost falls on a target whose pinned
spec-spine has no `scope` verb; such a target already lacks parts of spec
005 section 3.3.

**2026-12-09: a candidate that adds a spec is held.** The owner took the
recommendation: a work order builds one spec, and adding another is
authoring, which this corpus gives to a person.

**2026-12-09: no release of a strayed candidate is specified here.** The
owner took the recommendation: a person releases one by hand or by a new
run (spec 083), and `review land` keeps refusing an acceptance that is not
`accepted`. An operator release of an authority change is to be specified
as one of platform draft 009's signed human acts once those settle.

**2026-12-09: no default shared output.** The owner took the
recommendation: a repository without `landing.generated` sees its derived
shards held until it declares them, which is one line in its project
declaration.

**2026-12-25: a revision of a returned draft records no scope.** Spec 131
section 3.8 replaces the suite with its own checks, and the first confines the
candidate to the draft's `spec.md` and its shards. The rule of section 3.5 is
not run over it, and its record reads `not-recorded`.

**2026-12-25: the candidate's owners are asked for only when they are read.**
They set the mark of section 3.4 and nothing else, so a candidate with no
unclaimed path is not exported. When they are asked for and cannot be read, as
where the candidate left its index stale, the scope is `unknown`, and the
reason says it was the candidate's.

**2026-12-25: planners are read.** The pinned spec-spine reports them, so
section 3.9's second case is in force: a path the run's spec plans at the base
is `own`.

**2026-12-30: which answers of `scope evaluate` are read.** Every spec-spine
read document shares one version, so spec-spine 0.35.0 moved it to 0.14 for a
new document and left this one as it was. A real answer of each version over
this repository, compared, differs only in that version and the index hash;
0.14 is read. An answer that carries a version of its own, `documentVersion`,
which spec-spine plans for 0.36.0, is judged by it alone: 1.0 is read, and any
other value is a schema this build does not read, whatever the shared version
says.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-acceptance --locked --lib scope_
cargo test -p statecraft-cli --locked --test review_decision scope_
```
