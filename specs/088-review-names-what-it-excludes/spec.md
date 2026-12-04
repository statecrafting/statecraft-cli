---
id: "088-review-names-what-it-excludes"
title: "Setup profile revision 34: the AI review is told which changed paths it is not shown"
status: approved
implementation: complete
created: "2026-12-03"
summary: >
  Amends spec 002's setup profile and spec 041's review input. The managed AI
  review removes every path under the `review.exclude` prefixes from the diff
  and from the list of changed paths, and tells the model nothing about it. A
  change that adds a spec and its regenerated shards therefore reads as a spec
  with no shards, and the model reports them missing at a severity an answer
  in the pull request cannot clear. Revision 34 names the excluded changed
  paths in SUBJECT, tells the model they are part of the change, and makes the
  default exclusion the derived directory the target declares instead of one
  literal path.
amends:
  - "002-environment-lifecycle"
  - "041-review-authority-context"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
depends_on:
  - "002-environment-lifecycle"
  - "041-review-authority-context"
  - "068-finding-severity"
  - "077-guard-reads-derived-dir"
obligations:
  - id: "R-1"
    kind: requirement
    text: "SUBJECT carries a section that lists, for each review.exclude prefix under which the change touches a path, the prefix, the count of changed paths under it and their names up to 50 in all, sorted, with a line saying how many more there are when the list is cut; with no such path the section is absent and the input is revision 33's byte for byte."
    anchor: "3-1-what-subject-says"
  - id: "R-2"
    kind: requirement
    text: "The prompt states that a path listed as excluded is part of the change, is present at the head, is verified by other required checks and is not shown, and that it must not be reported as missing, uncommitted, stale or unreviewed."
    anchor: "3-2-what-the-prompt-says"
  - id: "I-1"
    kind: invariant
    text: "An excluded path is never a path a finding may cite: a verdict that cites one is refused as a verdict citing a path the diff does not change, as in revision 33."
    anchor: "3-3-what-does-not-change"
  - id: "I-2"
    kind: invariant
    text: "The excluded-path section is built from git's own name list for the same range, never from the candidate's files, and its bytes count against the fixed input of spec 041's budget."
    anchor: "3-3-what-does-not-change"
  - id: "R-3"
    kind: requirement
    text: "With review.exclude absent, its value is the derived_dir of the [layout] table of the target's spec-spine.toml as the plan reads it, and .derived when the target has no spec-spine.toml, no [layout] table or no such line; a recorded review.exclude is preserved."
    anchor: "3-4-the-default-exclusion"
  - id: "V-1"
    kind: verification
    text: "A change touching three paths under an excluded prefix and one outside lists the prefix, the count 3 and the three names in SUBJECT and shows none of them in PR DIFF or in changed paths; a change touching none renders revision 33's input; sixty excluded paths list fifty and a line naming ten more; a verdict citing an excluded path is refused; the prompt holds the sentence of section 3.2; a target declaring .derived defaults review.exclude to .derived, one declaring .statecraft/derived keeps revision 33's rendered workflow apart from the revision it names, and a recorded value survives an upgrade."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ai-review.sh"
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/src/flow.rs"
---

# 088: Setup profile revision 34: the AI review is told which changed paths it is not shown

## 1. Purpose

The managed AI review (`ai-review.sh`, rendered by the setup profile
`github-actions-rust`) reviews the three-dot diff of a pull request minus the
prefixes in `review.exclude`. The exclusion is applied as git pathspecs to
three reads at once: the diff, the numstat, and the name list that becomes
`changed paths` in SUBJECT. The prompt says "You see hunks, not the tree: do
not report that something is missing unless REPO CONTEXT shows it absent."

REPO CONTEXT is the base commit's file list. For a change that adds a spec,
the base holds no shard for it, the diff shows none and `changed paths` names
none. Every piece of evidence the model is given says the shards do not
exist, and the prompt's own rule then permits the finding. Measured on
spec-spine pull request 552 and on several here: the model reports the
regenerated index as missing or uncommitted, at `medium`.

Spec 068 lets a pull request answer a `low` finding in its description. A
`medium` finding needs the owner's exception, so a false finding about a
file the review chose not to show costs an owner act each time.

The review is right not to show generated files: they are large, and their
freshness is a required check of its own. What is wrong is that it does not
say so.

A second defect sits beside it. The default of `review.exclude` is passed to
the plan as the constant `.statecraft/derived`. A target whose
`spec-spine.toml` declares another derived directory, as the statecraft
platform repository declares `.derived`, gets a default that excludes
nothing it has, and its shards are sent to the model in full.

## 2. Territory

`ai-review.sh` and its prompt, the default of one setup parameter and the
revision's obligation line, all in `crates/statecraft-home/`. No product
verb, no workflow job and no required check changes.

## 3. Behavior

### 3.1 What SUBJECT says

The script takes the name list of the same range a second time, limited to
the `review.exclude` prefixes. When that list is not empty, SUBJECT gains
one section after `changed paths`:

```
excluded from this review (part of the change, present at the head, not shown):
  <prefix>: <n> changed path(s)
    <path>
    <path>
```

Prefixes appear in the order `review.exclude` gives them, and only those
under which the change touches a path. Paths are sorted bytewise. At most 50
names are listed across all prefixes; when more exist, the last line is
`... and <m> more, not listed`. The counts are always exact.

When the change touches no excluded path the section is absent, and the
whole input is what revision 33 assembles, byte for byte.

In a review split over several calls, every call carries the section, as
every call carries `changed paths`.

### 3.2 What the prompt says

The prompt gains one sentence, placed after the sentence about hunks and the
tree:

> SUBJECT may list paths excluded from this review: each is part of the
> change and present at the head, is verified by other required checks and
> is not shown to you, so never report one as missing, uncommitted, stale or
> unreviewed.

The prompt is otherwise revision 33's. Its digest, which the pre-screen
record of spec 054 carries as `claim.prompt`, therefore changes once, for
every project that adopts revision 34, whether or not a given change touches
an excluded path. Nothing compares that digest across revisions.

### 3.3 What does not change

- PR DIFF, `changed paths`, the numstat, the diff digest and the token
  budget's diff share are computed as in revision 33, without the excluded
  paths.
- A finding may cite only a path in `changed paths`. An excluded path is not
  one, so a verdict that cites it is refused as today.
- The section is trusted input in the sense of spec 041: its content is
  git's name list for the range, and a path name is data the script prints,
  never a file it reads. It is part of the fixed input when the budget of
  spec 041 section 3.3 is measured.
- A path name is printed as `git diff --name-only` quotes it. A name that
  git quotes stays quoted.

### 3.4 The default exclusion

With `review.exclude` absent from the setup input and from the record, its
value is one prefix: the `derived_dir` of the `[layout]` table of the
target's `spec-spine.toml`, read from the file the plan already reads for
its other checks. With no `spec-spine.toml`, no `[layout]` table or no
`derived_dir` line, it is `.derived`, spec-spine's own default, which is the
rule revision 31 uses for the policy-isolation guard. The value is validated
as every `review.exclude` entry is, and one that fails refuses the plan
naming `review.exclude` and the file it came from.

A target that declares `.statecraft/derived`, as every project this product
initializes does, renders the workflow revision 33 renders, apart from the
revision it names. A recorded `review.exclude` is preserved on upgrade as
every recorded parameter is: a project that recorded
`[".statecraft/derived"]` while declaring `.derived` keeps what it recorded,
and the plan says in one line that the recorded exclusion does not cover the
declared derived directory.

This default is fixed when the plan renders the workflow. It is not read
from the base commit at review time: `review.exclude` is a rendered
parameter in a file verified by digest, and a second source for it at run
time would let the two disagree.

## 4. Out of scope

- Showing excluded files to the model, in whole or as a digest.
- Letting a pull request answer a `medium` finding. Spec 068's line stays
  where it is.
- Other things the model cannot see and sometimes reports on: a cited
  founding-record entry outside the diff, and surrounding text of a hunk.
  The prompt already covers both in general terms.
- Adopting revision 34 in any repository.

## 5. Resolved decisions

**2026-12-03: name the paths, not only the prefixes.** A prefix alone tells
the model that something may be hidden. The names tell it that the shard of
the very spec it is reading is in the change, which is the fact the false
finding denies.

**2026-12-03: a bound of 50 names with exact counts.** A corpus-wide
refresh touches hundreds of shards. The count is the fact; the names past
the first 50 add tokens and no evidence.

**2026-12-03: the default follows the declaration at plan time.** Reading
the base commit's `spec-spine.toml` in the script, as the guard of revision
31 does, would be the stronger rule against a change that redeclares its
derived directory. Here it protects nothing: a change cannot widen the
exclusion without changing the rendered workflow, which is in the authority
set, and the guard already refuses a `spec-spine.toml` change that travels
with other paths.

**2026-12-03: choices made in the implementation, which the text left
open.** In SUBJECT the paths under one prefix are sorted among themselves,
and the bound of 50 is filled in prefix order, so the names cut are those of
the later prefixes; a prefix whose names are all cut keeps its line and its
count. A path under two listed prefixes is counted under each. The line about
the rest is indented as a prefix line is and counts every name not listed,
across all prefixes.

The plan reads `derived_dir` as the guard of revision 31 reads it at the
merge base: the first line of the `[layout]` table of the form
`derived_dir = "<value>"`, with optional spaces and an optional trailing
comment. Another TOML spelling of the same key does not read and gives
`.derived`, in the plan as in the guard, so the two read the same bytes the
same way. Trailing slashes are dropped, as an entry's are. The refusal is made
only where the default is used: a `review.exclude` that is recorded or
supplied is not replaced by the declaration, so a declaration that is no
entry refuses nothing then, and the plan says nothing about it.

The default is not recorded in the declaration, as no default is, so each
plan reads `spec-spine.toml` again and a project that later declares another
derived directory gets it at its next plan. A profile revision before 34
keeps the one path it rendered, which is what lets the plan reproduce the
bytes a recorded earlier revision wrote. An exclusion covers the declared
directory when one entry is that directory or a directory above it. The one
line is printed for a value the setup input supplies as for a recorded one,
names the value and the directory, and is carried in the plan's JSON as
`uncoveredDerived`. Every plan carries a `revision 34:` line among its
obligations, as each revision before it does.

**2026-12-03: one function gives a recorded selection its parameters.**
`setup::effective_parameters` takes a recorded revision, the target's
`spec-spine.toml` and the recorded block, and returns the parameters that
revision renders, the default of section 3.4 included. `land status` reads
the effective exclusion through it (spec 063), so the default is decided in
one place.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --test setup_workflows review_names_excluded_paths
cargo test -p statecraft-home --test setup_workflows the_default_exclusion_is_the_declared_derived_directory
cargo test -p statecraft-home --test setup_upgrade a_revision_thirty_three_project_upgrades_to_revision_thirty_four
```
