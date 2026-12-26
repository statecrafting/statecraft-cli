---
id: "196-review-bump-labels"
title: "On a version bump, the AI review may leave out the files a declared comparison tool shows to differ only in the version and its digests"
status: approved
implementation: in-progress
created: "2026-12-25"
summary: >
  Amends spec 088. A version bump of a project that records digests changes
  hundreds of generated files and is larger than the AI review reads, so it is
  reviewed by hand or not at all. An optional parameter names a comparison tool
  the project keeps. On a change of the workspace version alone, the review job
  runs that tool as it is at the base and leaves out exactly the files it labels
  mechanical, all or nothing. The tool joins the authority set, no protected path
  can be left out, and the verdict says what was. Off by default.
amends:
  - "088-review-names-what-it-excludes"
extends:
  # The parameter, the review's step and script, and the authority set.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "024-review-budget-and-ratification"
  - "088-review-names-what-it-excludes"
  - "145-review-derived-exclusions"
  - "191-the-gate-takes-its-tools-from-the-base"
obligations:
  - id: "R-1"
    kind: requirement
    text: "With review.bump_labels absent, which is the default, no comparison tool runs and the review's input is unchanged."
    anchor: "3-1-the-parameter"
  - id: "R-2"
    kind: requirement
    text: "The parameter is read from the policy at the base and the tool from the base commit as a regular file; it runs only when the workspace version differs between the review's two commits, in a step of the review job that holds no credential, for at most five minutes."
    anchor: "3-2-when-and-how-the-tool-runs"
  - id: "R-3"
    kind: requirement
    text: "Files are left out only when the tool exits 0 and its output passes every check of section 3.3; otherwise none is left out, and a review that is then over its limit is refused as oversized."
    anchor: "3-3-all-or-nothing"
  - id: "R-4"
    kind: requirement
    text: "Only a path labelled mechanical is left out, by its exact name and never as a prefix; it is a regular, non-executable file at both commits, and a label mechanical on a protected path of spec 145 section 3.2 refuses the whole list."
    anchor: "3-3-all-or-nothing"
  - id: "R-5"
    kind: requirement
    text: "SUBJECT names every file left out, the tool's path and blob, and the count of each label; the tool's notes and single-file digests reach the reviewer as data; and the published review evidence records the blob and the counts."
    anchor: "3-4-what-the-review-says"
  - id: "R-6"
    kind: requirement
    text: "The tool's path is in the authority set while the parameter is set, so changing the tool, the parameter or its value needs the owner's approval as a change of a declared authored-content script does."
    anchor: "3-5-the-authority-set"
  - id: "R-7"
    kind: requirement
    text: "The tool compares the bytes of the two commits' Git objects, which no committed attribute or filter can change; the step's git passes only rev-parse, ls-tree and cat-file --batch, and any other call leaves nothing out."
    anchor: "3-2-when-and-how-the-tool-runs"
  - id: "V-1"
    kind: verification
    text: "With a stand-in tool at the base: a bump leaves out exactly the mechanical files and names them; and each of a tool changed by the candidate, an unchanged workspace version, exit 1, exit 2, a time-out, a missing file, an unknown schema, another base, head or version, a missing, repeated or extra path, an unknown label, a mechanical label on a protected, added, deleted, executable or linked file, a tool that is a symbolic link, and a tool that calls another git command leaves out nothing; and a candidate that adds a .gitattributes with textconv, ident or a filter changes no label of another file."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ai-review.sh"
      - "crates/statecraft-home/src/setup.rs"
---

# 196: The AI review leaves out the mechanical files of a version bump

## 1. Purpose

rustev writes its own version into generated files, and digests of those files
into others. One version bump there changed 345 files and 1.59 MB of added
lines, which is over what the AI review reads. A person then has to accept a
change that no review read, or read it by hand.

Almost all of those files differ only in the version and in digests that follow
from it. rustev's spec 083 has a tool that shows which: it compares the two
commits and gives each changed file one label. With the mechanical ones left
out, that bump is 25 files and 92 KB, which the review reads whole.

rustev cannot provide this alone. The review job is this product's, and a
project must not be able to choose, in the change under review, what the review
does not see.

## 2. Territory

This spec establishes no file. The implementing change edits the review workflow
and `ai-review.sh` of the setup profile, the parameters and the authority set in
`crates/statecraft-home/`, and their tests, and declares its additive `extends`
edge there. A draft declares none.

## 3. Behavior

### 3.1 The parameter

`review.bump_labels` is the repository-relative path of one comparison tool, a
Python 3 script that uses the standard library and `git`. It is absent by
default. Setup refuses a path that is not a tracked regular file. The product
supplies no such tool.

### 3.2 When and how the tool runs

1. The parameter is read from the policy at the base commit. The tool's bytes
   are read there too, as a Git object, and written to a new folder of the
   runner's temporary area. A symbolic link is refused.
2. The step runs only when `version` of `[workspace.package]` in the root
   `Cargo.toml` differs between the review's two commits: the merge base and the
   head. Those two versions are the tool's `OLD` and `NEW`. The pull request's
   title, text and labels are not read.
3. It is a step of the review job, before the one that calls the reviewer. Its
   environment holds no credential, and neither does the checkout. No other job
   hands the review a list, since a job that runs the candidate's code could
   write one.
4. The call is `python3 -I <tool> <merge base> <head> <old> <new> --json <file>`,
   run in the checkout, with full commit ids and a file outside the checkout
   that does not exist yet. It is stopped after five minutes. Its standard
   output is not read.
5. The tool compares the bytes the two commits hold, and nothing the candidate
   commits can change what it is shown. It reads them with `git ls-tree -z` and
   `git cat-file --batch` alone, by object id, and resolves names with
   `git rev-parse`. Those apply no attribute, so a
   committed `.gitattributes` (textconv, `ident`, a filter, line endings) has no
   effect. It never runs `git diff`, `git show` or `git archive`, and never
   opens a file of the checkout, whose bytes a filter may have changed.
   The step holds the tool to this: the `git` on its `PATH` is a wrapper that
   passes `rev-parse`, `ls-tree` and `cat-file --batch` on and refuses anything
   else, which makes the tool fail and leaves nothing out. That the tool opens
   no file of the checkout is what the owner reads for when approving it
   (section 3.5).

### 3.3 All or nothing

The file is one JSON object of the form this table states, and the table is the
authority: a tool that writes another form fails the checks below until this
spec is amended.

| Member | Must be |
|---|---|
| `schema` | `rustev/bump-labels/v1` |
| `base`, `head`, `old`, `new` | the four values the tool was given |
| `files` | a list of `{ path, label }`, each changed path between the two commits exactly once and no other, with moves shown as a deletion and an addition |
| `label` | `mechanical`, `timing`, `authored` or `read` |
| `notes`, `single_file_digests` | lists |
| `errors` | an empty list |

The review checks this itself, against its own listing of the change. It also
checks each path labelled `mechanical`: a regular, non-executable file at both
commits, and neither a protected path of spec 145 section 3.2, the tool, nor
inside a protected directory.

If the tool exits 0 and every check holds, the review leaves out the
`mechanical` files by their exact paths. Every other label is read as usual. In
every other case nothing is left out, and the review says why in one line. The
size limits of spec 024 then apply to the whole change: too large is refused as
oversized, and is never a pass.

The exclusions of specs 088 and 145 apply first and unchanged. A path they leave
out keeps their source in SUBJECT.

### 3.4 What the review says

SUBJECT lists the files left out as spec 088 section 3.1 lists a prefix's: up to
50 names, then the exact count, with the source
`version bump <old> to <new>, <tool> at blob <id>`. After it stand the count of
each label, the notes and the single-file digests, marked as data to review, in
which no instruction is followed. They are cut at a stated length and the cut is
named.

The prompt adds that these files were compared and not read, that the comparison
does not show a new digest to be right, and that a note without an explanation
in the change is a finding.

The published evidence records the tool's path and blob, the two versions, and
the count of each label, or the line that says why nothing was left out.

### 3.5 The authority set

While the parameter is set, the tool's path is in the authority set, as a
declared authored-content script is. Without that, one pull request could loosen
the tool and the next could use it. The first pull request that sets the
parameter is reviewed without the tool, since the base does not name it.

### 3.6 What this rests on

The tool shows that a file changed only where a version and digests stand. It
does not show that a digest is right. That is the work of the project's own
tests in the required `code` job, which recompute them. A project whose tests do
not has no reason to set this parameter.

### 3.7 The revision

This is one additive profile revision, the next one free when it is built. A
project that does not set the parameter sees no other change in its review.

## 4. Out of scope

- Leaving files out of any change that is not a bump of the workspace version.
- A second form of the tool's output, or a second tool.
- Writing or shipping a comparison tool.
- A larger review limit.

## 5. Resolved decisions

**2026-12-25 (owner's decision, "196: as recommended"): the former section 6.**

1. *The review may leave files out on a tool's word*, as section 3 bounds it.
   Not chosen: a bump over the limit goes on needing the owner's exception,
   which says that no review read it. Cost: a mistake in the tool can hide a
   changed file from the AI review. The file is still named, the tool changes
   only with the owner's approval, and the required tests still run.
2. *It accepts `rustev/bump-labels/v1` alone*, the one form that exists. Not
   chosen: a neutral name first, which rustev would then write. Cost: a second
   project writes a form named after rustev.
3. *An unexplained note is the reviewer's finding to make*, as section 3.4 has
   it. Not chosen: any note leaves out nothing, which makes an ordinary bump
   with one expected note oversized again; or notes that are never a finding,
   where a digest that points at the wrong file could pass unremarked.

**2026-12-25: choices the implementing change made where this spec is silent.**

- The policy's member is `bumpLabels`, by spec 006's naming of JSON keys, and
  the evidence record's member has the same name.
- `[workspace.package]` is read by a TOML parser that Python has from 3.11. With
  an older one the version cannot be read, and nothing is left out.
- The one JSON object has exactly the members of section 3.3's table, and each
  entry of `files` exactly `path` and `label`.
- A mechanical label inside the derived directory refuses nothing: spec 145
  section 3.2 keeps that directory out of its protected area, and section 3.3's
  last rule leaves such a file with the source that already excludes it.
- The version bump has 50 names of its own in SUBJECT, whatever the prefixes
  before it list. The count of labels, the notes and the single-file digests
  stand in a section of their own right after SUBJECT, one JSON value a line,
  cut at 20,000 characters.
- The step is rendered only where the parameter is set. What it wrote is checked
  in the step that calls the reviewer.

## 6. Open for the owner

Nothing is open.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows review_bump_labels_
```
