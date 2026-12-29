---
id: "205-bump-comparison-in-the-verdict"
title: "The AI review's record keeps the comparison tool's notes, and its comment and check say what a version bump left out"
status: approved
implementation: in-progress
created: "2026-12-28"
summary: >
  Amends spec 196. On a version bump the AI review may leave out the files a
  project's comparison tool labels mechanical. The published record keeps the
  counts but not the tool's notes, and neither the comment nor the check's
  summary mentions the comparison. This spec records the notes, bounded and with
  their exact number, and adds one line to the comment, the skip notice and the
  summary. A project that does not set the parameter sees no change.
amends:
  - "196-review-bump-labels"
extends:
  # The review's script, the profile's revision and their tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "024-review-budget-and-ratification"
  - "068-finding-severity"
  - "196-review-bump-labels"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Where the tool's output passes every check of spec 196 section 3.3, the review record's bumpLabels holds notes with exactly the members count, the exact number of the tool's notes; listed, the first of them, whole, each as one string of compact ASCII JSON, while their total length as the record writes them is at most 4,000 characters; and cut, true exactly when listed holds fewer than count."
    anchor: "3-1-the-notes-in-the-record"
  - id: "R-2"
    kind: requirement
    text: "The review's comment, the notice of a review skipped after the comparison, and the summary of the statecraft-ai-review check each carry the same one line made from the record's bumpLabels: the two versions, the tool and its blob, the four counts and the number of notes, or why no file was left out."
    anchor: "3-2-the-line"
  - id: "R-3"
    kind: requirement
    text: "Every value in the line that the tool or the change can choose stands in a code span its content cannot close, with each run of control characters and line separators written as one space, each backtick as an apostrophe, and the value cut to 300 characters with the cut named, so no line is over 1,500 characters, and the text of no note is in the line."
    anchor: "3-2-the-line"
  - id: "R-4"
    kind: requirement
    text: "The record's bumpLabels holds bump, false exactly when the workspace version does not change and else true; a line is written only where bump is true, and never decided from the words of why."
    anchor: "3-3-where-no-line-stands"
  - id: "R-5"
    kind: requirement
    text: "A record made before this revision, which has no bump, publishes byte for byte as it did."
    anchor: "3-3-where-no-line-stands"
  - id: "V-1"
    kind: verification
    text: "With a stand-in tool at the base: no note; notes over the limit; one note longer than the limit; a deeply nested note; notes of quotes, control characters and characters outside ASCII, each published within the check's limit; a tool error; a why with backticks and a line break in a path; a why of several thousand characters, and one of backticks alone; a review skipped as oversized; a record of the revision before; and, byte for byte as in the revision before, the parameter unset and an unchanged workspace version."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ai-review.sh"
---

# 205: The verdict says what the version bump comparison left out

## 1. Purpose

Spec 196 lets the AI review leave out files of a version bump that a project's
own tool labels mechanical. rustev, which wrote that tool, asks in its spec 083
that the verdict name what was left out: the tool's blob, the counts and the
notes. Two things are missing.

1. The record holds the blob and the counts, and not the notes. The notes reach
   the reviewer and are gone when the job ends.
2. A person who reads the review sees none of it. The counts stand only in the
   run's artifact, which expires, and inside the JSON of the check.

## 2. Territory

This spec establishes no file. The implementing change edits `ai-review.sh` of
the setup profile and its tests in `crates/statecraft-home/`, and declares its
additive `extends` edge there. A draft declares none.

## 3. Behavior

"The record" is the evidence record of the review, and "the comparison" is what
its member `bumpLabels` holds.

### 3.1 The notes in the record

A comparison that passes every check of spec 196 section 3.3 gains the member
`notes`, also when the tool wrote none:

| Member | Holds |
|---|---|
| `count` | the exact number of notes the tool wrote |
| `listed` | the first notes in the tool's order, each as one string |
| `cut` | `true` when `listed` holds fewer than `count`, else `false` |

Each string is the note as compact JSON in ASCII. `listed` takes whole notes
until one would bring the total over 4,000 characters, counted as the record
writes the strings, with their quotes and escapes. That note and all after it
are left out.

A string, and not the note itself, because the check publishes the record
indented. A note of nested lists grows with the square of its depth there: in a
trial, eight notes of 3,200 characters became 672,000. The check refuses a text
over 65,535 characters and never cuts it, so such a note would stop the review
from being published.

A comparison that leaves nothing out because a check failed keeps its `why` and
gains no `notes`. What the reviewer is shown (spec 196 section 3.4) does not
change.

### 3.2 The line

One line is made from the comparison, by one function, and stands in three
places:

- the review's comment, between the review and its closing rule;
- the notice of a review that is skipped after the comparison was made, for
  example as oversized;
- the summary of the `statecraft-ai-review` check, as its last line.

Where the comparison passed its checks:

> Version bump `<old>` to `<new>`, compared by `<tool>` at blob `<blob>`:
> mechanical n (left out, not read), timing n, authored n, read n; notes n.

Where it did not:

> Version bump comparison: no file was left out: `<why>`

The words are on one line. `why` can hold a path the change chose, so every
value but the numbers stands in a code span, made in this order:

1. each run of control characters and line separators becomes one space;
2. each backtick becomes an apostrophe;
3. a value over 300 characters is cut to its first 300, and the word `(cut)`
   stands after its span;
4. the span is one backtick, a space, the value, a space and one backtick.

No line is then over 1,500 characters. The record keeps `why` whole and as it
was. A fence that grows with the value's backticks would keep them, but GitHub
does not read a very long one: in a trial, a value of 300 backticks was left
outside its span.

The text of a note is never in the line: notes describe files the change
controls, and they are data in the record alone.

### 3.3 Where no line stands

There is no line where the record has no `bumpLabels`, which is every review of
a project that does not set the parameter.

There is none either where the workspace version does not change, which is most
pull requests of a project that does. `bumpLabels` gains the member `bump` for
this: `false` in that case alone, else `true`. The comparison step writes the
case as a file of its own beside `why`, so nothing reads the words of `why`. A
version that cannot be read is not this case: `bump` is `true` and the line
stands.

A record made before this revision can be published again when a pull request is
edited (spec 068). It has no `bump`, so it gets no line and publishes as it did.

### 3.4 The revision

This is one additive profile revision, the next one free when it is built. The
parameter, the tool's form, what is left out and the authority set stay as spec
196 has them.

## 4. Out of scope

- Printing notes in the comment.
- A new reason to leave a file out, or a new check of the tool's output.
- Whether a project needs this line on a bump before it calls its own work
  complete. That is the project's owner's to say.

## 5. Resolved decisions

**2026-12-28 (the owner): this is built as the next profile revision, together
with the next profile change that is ready.** It was the draft's one open
question, and the owner took its recommendation. Every adopter takes one
more revision, though only a project that sets `review.bump_labels` sees a
change, so a profile change that is ready then shares the revision.

**2026-12-28: choices the implementing change made where this spec is silent.**

- It is revision 52, and alone in it: no other profile change was ready.
- The step's file is `bump`. It holds `true` or `false` beside every `why`
  the step writes.
- In the skip notice the line stands between the reason and the sentence that
  says the pull request was not reviewed.

## 6. Open for the owner

Nothing is open.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows review_bump_verdict_
```
