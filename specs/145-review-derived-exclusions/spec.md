---
id: "145-review-derived-exclusions"
title: "Setup profile revision 44: the AI review also excludes the generated outputs the base declares and another required check verifies"
status: approved
implementation: complete
created: "2026-12-10"
summary: >
  Amends spec 088. The AI review leaves out the prefixes review.exclude
  names, rendered into the workflow, so each generated tree an adopter adds
  costs a re-render and an owner exception; rustev lists seven. Revision 44
  derives two more kinds of exclusion at review time from the base commit:
  the derived directory spec-spine.toml declares, and the outputDir of each
  reference export request that governance.extra_checks runs reference check
  on. Each is a tree another required check verifies. They are added to
  review.exclude's prefixes, guarded so that none can hide a spec, the
  authority set or the whole tree, and named in SUBJECT with their source,
  as spec 088 names every excluded path.
amends:
  - "088-review-names-what-it-excludes"
extends:
  # The ai-review.sh template, the revision and its obligation line, and the
  # tests. Declared ahead of the code: see section 5, 2026-12-11.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "041-review-authority-context"
  - "077-guard-reads-derived-dir"
  - "088-review-names-what-it-excludes"
  - "144-governance-extra-checks"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The review adds to the prefixes review.exclude names, after them and without repeats, the derived_dir of the [layout] table of spec-spine.toml at the base, and the outputDir of the export request at the base named by each reference check entry of parameters.extraChecks in the policy at the base; nothing is read from the candidate."
    anchor: "3-1-the-derived-prefixes"
  - id: "R-2"
    kind: requirement
    text: "A derived prefix is added only when it is a plain repository-relative path of letters, digits, '.', '_', '-' and '/', not empty, not '.', not absolute, with no '..' segment, and neither lies inside nor contains any protected path: specs/, standards/, .github/, .claude/, scripts/, the .statecraft/ area other than the declared derived directory, AGENTS.md, REVIEW.md, spec-spine.toml, the policy file, every governance-context document the review reads at the base (spec 041), and the export request itself; any other value is not added, and SUBJECT says which and why."
    anchor: "3-2-the-guard"
  - id: "R-3"
    kind: requirement
    text: "SUBJECT's excluded-path section of spec 088 lists the changed paths under each derived prefix as it lists review.exclude's, with the prefix's source (review.exclude, spec-spine.toml derived_dir, or reference export <request>), and the prompt's statement of spec 088 section 3.2 covers them."
    anchor: "3-3-what-the-review-says"
  - id: "R-4"
    kind: requirement
    text: "Every plan carries a revision 44 line among its obligations; a revision 43 project upgrades in one ordinary plan in which ai-review.sh is the only template whose text changes beyond the revision and identity it names; review.exclude, its default and the gate are unchanged."
    anchor: "3-4-the-revision-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "With a base declaring a derived directory and one reference check whose request names an outputDir, a change touching both and a source file shows only the source file in PR DIFF and lists both prefixes with their sources in SUBJECT; a candidate that changes spec-spine.toml, the policy or the request changes nothing about the exclusion; each guarded value (., empty, traversal, absolute, specs/, standards/spec/, .github/, .claude/, a governance-context document, an unreadable or non-JSON request) is not added and is named; with no extra checks the input is revision 43's apart from the derived directory already in review.exclude."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ai-review.sh"
      - "crates/statecraft-home/src/setup.rs"
---

# 145: Setup profile revision 44: review exclusions derived from declared generated outputs

## 1. Purpose

`review.exclude` is rendered into the AI review workflow as a list of
prefixes, and spec 088 made its default the derived directory the target
declares. Every other generated tree is listed by hand. Issue #682 (from
#437 item 1): rustev's list has seven entries, each a generated or measured
tree with its own check, and each addition needed a re-render and an owner
exception.

Two of those trees are already declared somewhere the review can read at
the base: the derived directory in `spec-spine.toml`, and the output
directory of a reference export whose `reference check` the governance job
runs (spec 144). This revision reads both at review time.

## 2. Territory

This spec establishes no file. It changes the `ai-review.sh` template under
`crates/statecraft-home/profiles/github-actions-rust/scripts/`, the revision
and its obligation line in `crates/statecraft-home/src/setup.rs`, and the
tests under `crates/statecraft-home/tests/`. The implementing change
declares its additive `extends` edge on `crates/statecraft-home/`; a draft
declares none.

## 3. Behavior

### 3.1 The derived prefixes

Before it builds the diff, the review reads from the base commit, never the
candidate:

1. `spec-spine.toml`'s `[layout]` `derived_dir`, read as spec 077 reads it
   (`.derived` when none is declared); and
2. for each entry of `parameters.extraChecks` in the policy at the base
   whose verb is `reference check`, the request document it names, at the
   base, and its top-level `outputDir` string.

Each value that passes section 3.2 is appended to the prefixes
`review.exclude` names, in that order, skipping one already present. The
diff, the changed-path list and the numstat then leave it out exactly as
they leave out `review.exclude`'s prefixes.

Each derived prefix is a tree another required check verifies: the derived
directory by `spec-spine check` in `governance`, a reference output by the
`reference check` the same entry runs. A reference export whose check the
governance job does not run excludes nothing.

### 3.2 The guard

A value is added only when it is a plain repository-relative prefix: only
letters, digits, `.`, `_`, `-` and `/`; not empty and not `.`; not absolute;
no `..` and no empty segment. It must also not cover what the review exists
to read or the rules it is judged by. A value is not added when it is
equal to, contains, or lies inside any protected path:

- `specs/`, `standards/`, `.github/`, `.claude/` and `scripts/`;
- the `.statecraft/` area, except the derived directory `spec-spine.toml`
  declares, which is item 1 of section 3.1;
- `AGENTS.md`, `REVIEW.md`, `spec-spine.toml` and the policy file;
- every governance-context document the review reads at the base (spec
  041: the defaults and `review.context_paths`); and
- the request document itself.

The list protects by location, so a reference output placed among
governance or agent-instruction files is reviewed like any other change
there. A request that is absent at the base, not
JSON, or without a string `outputDir` adds nothing. In each case SUBJECT
carries one line naming the value, its source and why it was not added, and
the review proceeds.

### 3.3 What the review says

SUBJECT's excluded-path section (spec 088 section 3.1) lists each prefix
under which the change touches a path, now with its source:

```text
  .statecraft/derived/ (spec-spine.toml derived_dir): 3 changed path(s)
  docs/reference/ (reference export docs/reference/export-request.json): 12 changed path(s)
```

with names up to 50 in all, as before. The prompt's statement that a listed
path is part of the change, verified by other required checks and not to be
reported as missing (spec 088 section 3.2) applies to them unchanged. A
verdict that cites an excluded path is refused as before.

### 3.4 The revision and the upgrade

The profile becomes revision 44 with a new identity, and every plan carries
an obligation line for it. A revision 43 project upgrades in one ordinary
plan in which `ai-review.sh` is the only template whose text changes beyond
the revision and identity; a second plan writes nothing. `review.exclude`,
its default and its validation are unchanged, and a project may still list
a derived prefix there.

## 4. Out of scope

- A parameter naming further declarations to derive from (issue #437 item
  1's `review.exclude_generated_from`); two sources are read, and a third
  joins with a revision.
- Removing entries from an adopter's `review.exclude`.

## 5. Resolved decisions

**2026-12-10 (owner's decision): derive exclusions from declared generated
outputs.** The derived directory and spec-spine's declared reference export
`outputDir` are excluded in addition to `review.exclude`, read at the base,
and reported by the review as excluded, as spec 088 names what it excludes.
Accepted at lower priority. The owner confirmed the recommendation in
session on 2026-12-10 (issue #682).

**2026-12-10: only outputs a required check verifies.** A reference export
is excluded only through a `reference check` entry of spec 144, so no tree
leaves the review without a check that judges it.

**2026-12-10 (owner's decision): moving the request's `outputDir` is not an
authority change.** Former section 6 item 1. The owner took the
recommendation: the request file stays out of the authority set, as spec 144
has it. Section 3.2's guard keeps specs, standards, agent instructions,
governance documents, the authority set and the whole tree in the review,
and every excluded changed path is still named in SUBJECT.

**2026-12-11: the `extends` edge is declared ahead of the code.** Section 2
has the implementing change declare the edge on `crates/statecraft-home/`.
This spec is to be built by `loop run` (spec 083), and a candidate that adds
an `extends` edge to its own spec is an authority change that stops the loop
(spec 083 section 3.15), so the edge is on `main` before the run. It is the
edge section 2 names and no other; what the spec requires is unchanged.

**2026-12-11: how a derived prefix is shown.** Section 3.3 shows a derived
prefix with a trailing `/` and its source. A derived value already in
`review.exclude`, with or without a trailing `/`, is not repeated: its line
is shown as a derived prefix with the source `review.exclude` (R-3), which is
the one line V-1 lets differ from revision 43. Every other prefix
`review.exclude` names is listed as in revision 43, with no label. The notes
of section 3.2 sit in SUBJECT under their own heading, `derived exclusions
not applied`, after the excluded-path section.

## 6. Open for the owner

1. **A request file that moves `outputDir`.** Closed by the owner on
   2026-12-10 (section 5): the request file stays out of the authority set,
   so moving its `outputDir` is not an authority change. Kept as a numbered
   entry so later references stay stable.

## Verification

Each line is one command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows review_derived_exclusions_
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_three_project_upgrades_to_revision_forty_four
```
