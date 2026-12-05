---
id: "105-cross-spec-edit-held"
title: "A candidate that changes another spec's text is an authority change"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 005 and 082. A builder's candidate changed the text of a spec
  its work order did not build, and acceptance called it accepted. A
  candidate that modifies or removes the spec.md of any spec other than its
  own now reads as an authority change: acceptance withholds the receipt,
  the acceptance record lists the path, and no policy lands it.
amends:
  - "005-acceptance-and-evidence"
  - "082-judges-and-decision"
extends:
  # The pure rule: which changed paths are another spec's text.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-acceptance/" }, nature: corrective }
  # `accept` observes the changed paths and applies the rule.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
depends_on:
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "082-judges-and-decision"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A candidate whose diff against the attempt's base modifies or removes specs/<directory>/spec.md for any directory other than the work order's own spec is an authority change: acceptance does not accept it on its own suite, and its reason is authority-change with a note naming each such path."
    anchor: "3-1-the-rule"
  - id: "R-2"
    kind: requirement
    text: "The acceptance record's authorityPaths lists each such path, so the policy's decision is hold, authority-change, and the account's next step is the operator's, authority-change."
    anchor: "3-2-what-is-recorded"
  - id: "I-1"
    kind: invariant
    text: "A change to the work order's own spec.md, a spec.md the candidate adds, and any path under .statecraft/derived/ are not held by this rule; it reads no class of the delta report and no spec's status."
    anchor: "3-1-the-rule"
  - id: "V-1"
    kind: verification
    text: "A candidate that edits another spec's text is accepted as failed, authority-change, with that path in authorityPaths, and review decide holds it authority-change; a candidate that edits its own spec, adds a new spec and changes a derived shard is accepted; the path rule holds the other spec's text whether modified or removed, matches the own spec by full id or ordinal, and ignores paths that are not a spec's text."
    anchor: "verification"
    inputs:
      - "crates/statecraft-acceptance/src/authority.rs"
      - "crates/statecraft-cli/src/accept.rs"
---

# 105: A candidate that changes another spec's text is an authority change

## 1. Purpose

In run `091-provider-qualify` the builder's candidate added a row to spec
002 section 3.11, an approved spec the work order did not build. The rule of
this corpus is that a change to what an approved spec requires is a new
amending spec, and that a builder never rewrites an approved spec. Yet
`accept` recorded the candidate `accepted` with `authorityPaths: []`, the
judge returned `no-findings`, the committed policy decided `land` and the
pull request was delivered; only the hosted review and the `governance`
check caught it.

The cause is a deliberate exclusion. Spec 005 section 3.3.2 reads the delta
report's `requirement` class as no member, because a spec body edit is the
ordinary shape of work and the coupling gate requires the owning `spec.md`
in the same diff. That reasoning holds for the spec being built and for no
other: no work order authorizes its builder to change another spec's text.

## 2. Territory

No file is claimed. The rule is a function of `crates/statecraft-acceptance/`
(spec 005's), and `accept` in `crates/statecraft-cli/` (spec 006's) observes
the paths it reads and applies it.

## 3. Behavior

### 3.1 The rule

A candidate's **other spec texts** are the paths that:

1. the candidate's diff against the attempt's recorded base commit modifies
   or removes, compared tree to tree with rename detection off, so that a
   moved spec text is its removal plus an addition;
2. have exactly the shape `specs/<directory>/spec.md`; and
3. name a directory that is not the work order's own spec. The own spec is
   the run's spec id, which is the run id (spec 006 section 3.1), the id
   `accept` already names the suite's plan by. A directory is the own spec when it equals that id,
   or, when the id is an ordinal with no slug, when it begins with the
   ordinal and a hyphen.

When a candidate has any, the acceptance is an **authority change** under
spec 005 section 3.3: it is not accepted on the strength of its own suite,
no receipt is minted, and the reason is `authority-change` with a note that
names each other spec text and says that a human decision recorded outside
the candidate is required.

What the rule does not hold:

- the work order's own `spec.md`, which the build is expected to change;
- a `spec.md` the candidate adds, because a new spec is not another spec's
  text; it is still judged by review;
- anything under `.statecraft/derived/`, which changes with every spec edit
  and does not have the shape of rule 2.

The rule is by path. It reads no class of the delta report, so it holds
whether or not a report was obtained, and it reads no spec's status: a
`draft` other spec is held as an approved one is (section 5).

### 3.2 What is recorded

The acceptance record of spec 082 section 3.5 lists each other spec text in
`authorityPaths`, beside the paths the declared members and the delta report
already put there. So spec 082 section 3.7's condition "the acceptance
record lists no authority-set path" is unmet, `review decide` records `hold`,
`authority-change`, and `review show` names the operator's step with reason
`authority-change` (spec 082 section 3.11). The meaning of `authorityPaths`
widens by exactly this: a listed path may be another spec's text. No field is
added, and no record already written changes meaning.

### 3.3 The amended specs

Spec 005 section 3.3.2's `requirement` row now reads: no member, except on
another spec's text as section 3.1 defines it, which is the **policy**
member, the corpus-side member case 1 names as "the specs themselves". This
is a membership answer, which spec 005 keeps as this product's own; it is not
a classifier, because it reads no class and decides nothing about how the
base would classify the change. Spec 001 section 3.5's set is unchanged.

Spec 082 sections 3.5 and 3.7 read `authorityPaths` as section 3.2 states.
No acceptance command of either amended spec is replaced, so this spec
declares no `amends_verification`.

## 4. Out of scope

- The two edits a builder may make to its own spec (adding a file to its
  `establishes` list, appending a dated section 5 entry) and any other edit
  of the own spec. Policing what a builder changes in its own spec is a
  different rule and is not made here.
- Paths outside `specs/<directory>/spec.md`: `standards/`, `AGENTS.md`, the
  decision record. Those are governed by their own members or by review.
- A target whose spec-spine configuration puts specs under another root.
- A spec the candidate adds that carries an `amends` edge: review judges it.

## 5. Resolved decisions

**2026-12-04: by path, not by status.** Acceptance has no typed read of the
corpus's statuses at the base, and adding one would make `accept` run a
second spec-spine verb against the target. The rule holds any other spec's
text instead. A builder has no authority over another spec in either state:
a `draft` is amended in place by its author, not by a work order for a
different spec.

**2026-12-04: acceptance, not a new policy condition.** The rejected
alternative was a new review-policy condition (`cross-spec-edit`) evaluated
by `review decide`. It would need a new condition word, a new account reason
and a new record field, and it would leave `accept` calling the candidate
`accepted`, which is the false statement the run recorded. Reading the path
as an authority-set member reuses the route spec 082 already holds closed:
a candidate that touches the authority set is never landed by policy.

**2026-12-04: rename detection off.** `accept`'s list of changed paths uses
git's default rename detection, under which a renamed spec text appears only
under its new name. The rule's own comparison turns it off, so moving another
spec's text is its removal and is held.

**2026-12-04: implementation.** `authority::other_spec_texts` is the path
rule and `authority::holding_other_spec_texts` makes a verdict with any an
authority change, keeping its note and adding the paths. `accept` reads
rule 1's paths with `git diff --no-renames --diff-filter=a` against the
attempt's base, adds the texts to `authorityPaths` and passes the held
verdict to `mint`. The verdict's member lists are unchanged: the paths are
in the record and in the note.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-acceptance --locked --lib authority::tests::cross_spec_
cargo test -p statecraft-cli --locked --test review_decision cross_spec_
```
