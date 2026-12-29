---
id: "206-approved-text-needs-the-owner"
title: "The gate asks the owner's signed act for a change to an approved spec's text, read from the two trees"
status: approved
implementation: in-progress
created: "2026-12-29"
summary: >
  Amends specs 024, 119, 133 and 172. The gate asks the owner's signed act when
  a spec becomes approved and when it becomes complete, and asks nothing when
  the text of an approved spec changes afterwards. AGENTS.md says such a change
  is a new spec, and nothing holds a pull request to it. A new profile revision
  has ci-gate read each changed spec.md that the base approves. It asks the
  owner's act when text outside a short exempt list changes, and when an
  existing command of the Verification section is changed or removed. What a build
  writes as its ordinary work stays free. That leaves one hole, which this spec
  names: the decisions section can say anything.
amends:
  - "024-review-budget-and-ratification"
  - "119-signed-owner-exception"
  - "133-mechanical-completion-rule"
  - "172-signed-act-verification"
extends:
  # The gate, its workflow, the parameter, the profile's revision and their tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "001-boundaries-and-authority"
  - "002-environment-lifecycle"
  - "024-review-budget-and-ratification"
  - "119-signed-owner-exception"
  - "133-mechanical-completion-rule"
  - "169-github-app-identities"
  - "172-signed-act-verification"
obligations:
  - id: "R-1"
    kind: requirement
    text: "ci-gate reads the change from the base and the head alone, with no job's claim and without spec-spine: each path named spec.md among the candidate's changed paths, renames read as a deletion and an addition, whose status at the base is approved."
    anchor: "3-1-which-files-are-read"
  - id: "R-2"
    kind: requirement
    text: "Such a file changes approved text when it is absent or not a regular file at the head, when its front matter at either commit is not in the plain form the ratification rule reads, or when anything differs outside the exempt parts: the front matter keys extends, establishes, depends_on and implementation, front matter comments and blank lines, the sections the policy names as records, and the Verification section."
    anchor: "3-2-text-outside-the-exempt-parts"
  - id: "R-3"
    kind: requirement
    text: "Such a file also changes approved text when the lines inside the verify blocks of its Verification section at the base that are not blank do not all stand in that section at the head, inside verify blocks of the same label, unchanged and in their order; the lines outside those blocks are free."
    anchor: "3-3-an-existing-verification-command"
  - id: "R-4"
    kind: requirement
    text: "The optional parameter governance.spec_records lists one to eight section names, each 1 to 80 characters on one line, none of them Verification; unset, it is the one name Resolved decisions; ci-gate reads it from the base's policy and never from the candidate."
    anchor: "3-4-the-names-of-the-record-sections"
  - id: "R-5"
    kind: requirement
    text: "A change to approved text requires the owner exception, and so the owner's signature, exactly where and as a ratification does: on a pull request, in the merge queue by the record of the entry's pull request, and reported on a push; one signature admits it together with every other reason the same pull request gives; no cell act admits it."
    anchor: "3-5-what-the-gate-asks"
  - id: "R-6"
    kind: requirement
    text: "The gate names each such file with the part that changed: the front matter key, the section, a changed or removed Verification command, the file gone, or front matter that does not read plainly."
    anchor: "3-5-what-the-gate-asks"
  - id: "I-1"
    kind: invariant
    text: "Every rule by which the gate required the owner exception before this revision is unchanged, the review's verdict is not consulted, and a pull request that changes no spec approved at the base is judged as before."
    anchor: "3-5-what-the-gate-asks"
  - id: "V-1"
    kind: verification
    text: "With a review that reports nothing, the rendered gate blocks, and with the signed exception passes, an approved spec with a changed requirement, obligation, title, status or amends list; a deleted and a renamed one; a section moved into a record section; a changed, a removed and a reordered Verification command; a Verification command left in place and put outside its block, or in a block of another label; and front matter that does not read plainly. It asks nothing for a draft, a new spec, each exempt key, a front matter comment, an entry added to or changed in a record section, a Verification command added, a sentence of the Verification section changed or removed, and a heading inside a code block. The merge queue and a push judge the same. The parameter is refused in every other form, and one the candidate carries changes nothing."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ci-gate.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
---

# 206: A change to an approved spec's text needs the owner

## 1. Purpose

The owner approves a spec by a signed act over its text. After that, anyone
whose pull request passes the review can change that text. The gate asks for
the owner when `status` becomes `approved` (spec 024), when `implementation`
becomes `complete` (spec 133), when the gate's own files change, and when a
finding is not answered. It asks nothing when an approved requirement is
reworded.

`AGENTS.md`, "Amending an approved spec", says that such a change is a new spec
with an `amends` edge. That is a rule for people and sessions. This spec gives
the gate a rule it can compute.

### 1.1 What the rule would have caught here

Measured on this repository's `main` at `f2908e79`, for the commits since
2026-12-01. 318 commits edit a spec that was approved before them.

| Rule | Commits it asks about | Of these, a requirement changed |
|---|---|---|
| Text outside the exempt parts (section 3.2) | 27 | 10 |
| An existing Verification command (section 3.3) | 1 | 0 |
| Either | 28 | 10 |

The first two columns are counted by a script that follows sections 3.2 and 3.3.
The last is one reading of each commit's diff by the session that wrote this
draft. "A requirement changed" means that a requirement, an obligation or what
is accepted reads differently afterwards; whether the owner had agreed to the
change at the time was not checked. The ten are `48b2c87c`, `097f8695`,
`c8fd8b35`, `0aca4510`, `f019a6e3`, `c371ec8c`, `093d0db5`, `c9c66ec1`,
`01f22e5e` and `7e5ffa84`.

The other 17 of the first rule are pointers, territory notes, records under
another heading, and open questions being answered. The one of the second rule
changes a command, to cover one more crate; none removes a command. Holding every
line of the Verification section, sentences included, would have asked about 33
commits and 53 in all, and about no further changed requirement. Most of the 33
replace a line such as "Pending implementation" with the commands the build wrote.

## 2. Territory

This spec establishes no file. The implementing change edits `ci-gate.sh` and
`statecraft-ci.yml` of the setup profile, the parameter and the revision in
`crates/statecraft-home/`, and their tests, and declares its additive `extends`
edge there. A draft declares none.

## 3. Behavior

### 3.1 Which files are read

Of the paths the candidate changes from its fork point, the list the
ratification rule reads, each `spec.md` is read at the base and at the head. The
rule applies when `status` at the base is `approved`, read as the ratification
rule reads it. The base decides, so moving a spec out of `approved` in the same
change does not avoid the rule.

A draft, a spec in any other status and a new spec are not read here.

### 3.2 Text outside the exempt parts

The file changes approved text when anything outside these parts differs:

| Exempt | Why |
|---|---|
| Front matter `extends`, `establishes`, `depends_on` | A build declares what it touches. |
| Front matter `implementation` | Spec 133 judges it. |
| Front matter comments and blank lines | They state nothing to a reader of the front matter. |
| The record sections (section 3.4) | A build records its choices there. |
| The section `Verification` | Section 3.3 judges it. |

The list says what is exempt and never what counts. A key or a section nobody
thought of therefore asks for the owner. `status`, `title`, `summary`, `amends`
and `obligations` (a key spec-spine reads itself, and 183 specs here carry)
count, and so do the text before the first section and every
other section.

A section starts at a level 2 heading outside a code block and ends at the next
one. Its name is the heading without a leading number. Sections of one name are
read as one, in their order. Text moved from another section into an exempt one
is missing where it stood, so it counts.

A file that is gone at the head changes approved text, and so does a rename. So
does a file whose front matter at either commit is not in the plain form of the
ratification rule, because what it says cannot be read with certainty.

### 3.3 An existing Verification command

Adding a command is a build's work. Changing or removing one can weaken what is
accepted. A command is a line inside one of the section's `verify` blocks: a code
block whose label begins with `verify:`, as `verify:cli` does. The lines of those
blocks at the base that are not blank must all stand in the section at the head,
in blocks of the same label, unchanged and in their order. Lines may be added
between them.

The label counts because spec-spine runs the commands of a `verify:cli` block
and of no other. Without it, a new label would stop a command and leave its line
in place.

The sentences around the blocks are free.

### 3.4 The names of the record sections

Projects name this section differently. `governance.spec_records` is an optional
list of one to eight names. Unset, it is `Resolved decisions` alone. A longer
list exempts more, so it is part of the policy: the gate reads the base's, and a
change to it is an authority change, as every change to the policy is.

`Verification` is not in the list and cannot be: section 3.3 holds it.

### 3.5 What the gate asks

A change to approved text requires the owner exception where a ratification
does, and is admitted by the same signature. A pull request that is also a
ratification, a move to complete or an authority change needs one signature for
all of it.

The gate names each file and what changed in it, so the owner sees where to
look before signing.

No act from the cell admits it. The table of spec 172 section 3.5 has no kind
for this change, and a kind that means something else must not stand in for it.

### 3.6 What this rule does not see

**An entry in a record section can change what an approved requirement means,
and the gate asks nothing.** This holds for an entry that is added, changed or
removed. Almost every build adds one: asking for each would ask for the owner's
signature on nearly every build. The review stays the only guard there, and
the rule of `AGENTS.md` that a changed requirement is a new spec still binds.

Four smaller limits:

- A sentence of the Verification section, such as one that says what a manual
  check must show, can change unseen unless the obligation that states it changes
  too.
- An added command can contradict one that stands.
- An exempt front matter key can widen what a spec claims or extends. The
  coupling gate judges that.
- The gate asks who agreed. It does not say whether a new spec was the right
  form for the change.

### 3.7 The revision

This is one profile revision, the next one free when it is built. No required
check and no branch protection changes. A project that upgrades and sets no
parameter has the rule, with the one default name.

## 4. Out of scope

- Judging what a change means.
- Changes to documents other than `spec.md`.
- A cell act for this reason, which needs a kind the platform defines.
- Specs already changed. The rule applies from the revision on.

## 5. Resolved decisions

**2026-12-29 (the owner): draft a rule by which the gate asks his signed act for
a change to an approved spec's text, with two narrow rules, and change nothing
in the gate before he approves it.** The two were text outside the exempt parts,
and an existing Verification line changed or removed. A third, an existing line
of the decisions section changed or removed, was counted and not taken: it would
have asked about 38 commits.

**2026-12-29 (the owner, "decisions: go with recommended"): the former section
6.**

1. *Section 3.3 holds the commands alone*, the lines inside `verify` blocks. Not
   chosen: the whole section, which would have asked about 53 commits instead of
   28 and about no further changed requirement, and would have stopped most
   builds, and every unattended run, at a sentence that says the tests are not yet
   written. Cost: the first of the smaller limits in section 3.6.
2. *Every adopter gets the rule by upgrading*, with no way to turn it off, as the
   ratification rule is. Not chosen: only a project that sets a parameter, since
   a rule that must be turned on protects least where it is needed most. Cost: a
   project whose record section has another name must set
   `governance.spec_records` when it upgrades, or its builds ask for a signature
   each time.

With the sentences free, the line that opens a block is free too. Section 3.3
therefore holds each command to the label of its block.

**2026-12-29: choices the implementing change made where this spec is silent.**

- It is revision 53, and alone in it.
- A command is what spec-spine reads as one, because spec-spine runs it. So the
  Verification section also ends at a line that begins `## ` inside a code block,
  a second Verification section is not exempt, and any line that begins with
  three backquotes opens or closes a block. Without this, one added line could
  stop every command below it and leave each in place.
- A code fence in Verification with a character outside ASCII on its line asks
  for the owner, because readers differ on what counts as white space. So does a
  file that holds a NUL byte.
- Sections that change places count as a change. Blank lines that end a section
  do not.
- A `#` inside a quoted or a block text of the front matter is text and no
  comment.
- The governance job starts the exception job by asking the base's `ci-gate.sh`,
  so the rule has one copy. Where that copy gives no answer, as on the first pull
  request after an upgrade, a changed `spec.md` asks for the exception.
- `governance.spec_records` refuses a name with a section number or with space
  around it, and a name said twice: the first two could never match.

## 6. Open for the owner

Nothing is open.

## Verification

The implementing change wrote the tests.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows approved_text_
cargo test -p statecraft-home --locked --lib spec_records_
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_fifty_two_project_
```
