---
id: "214-finished-work-is-kept"
title: "A new start keeps finished work that no candidate holds, until a person says to discard it"
status: approved
implementation: in-progress
created: "2026-12-31"
summary: >
  Amends spec 093. When a provider finishes its work and the product then
  refuses to take it over, no candidate holds that work and the run's workspace
  is the only place with all its files. Starting the run again removes the
  workspace. This makes such a start refuse, say how to keep the files, and go on
  only when the person adds a flag that says to discard them. It also makes run
  say when a completed attempt left no candidate, and why.
amends:
  - "093-workspace-follows-base"
extends:
  # The begin of an attempt, and its preparation record.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The flag of `run`, its dry run and its answer.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "048-run-operations"
  - "084-the-run-commits-the-candidate"
  - "093-workspace-follows-base"
  - "094-run-dry-run-and-run-path-doctor"
obligations:
  - id: "R-1"
    kind: requirement
    text: "An attempt whose begin would remove the run's workspace under spec 093 section 3.2 is refused work-not-taken-over, exit 2, before any record is appended, any file is removed and any process exists, when an attempt since the workspace's current preparation ended with its provider claiming completed and no later or same attempt's record says that its candidate was empty; the refusal names that attempt and the workspace, says to copy the workspace first, and names the flag of R-2."
    anchor: "3-1-the-refusal"
  - id: "R-2"
    kind: requirement
    text: "run --discard-work goes on where R-1 refuses, as spec 093 has it, and the preparation record says that a person asked for it; no other verb takes the flag or implies it."
    anchor: "3-2-discarding-it"
  - id: "R-3"
    kind: requirement
    text: "run --dry-run gives the refusal of R-1 where run would, and with the flag reports that the workspace would be removed; it removes nothing."
    anchor: "3-3-the-dry-run"
  - id: "R-4"
    kind: requirement
    text: "The --json answer of run carries the candidate member its outcome records, and has none where the outcome has none; where that member's state is not committed, the text says that there is no candidate and why, and, unless the state is empty, where the files are and to copy them before running again."
    anchor: "3-5-what-run-says"
  - id: "I-1"
    kind: invariant
    text: "A run with a candidate in force, a rework, and a start that would not remove the workspace behave as spec 093 has them."
    anchor: "3-4-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.6's table gives the result that row names."
    anchor: "3-6-scenarios"
    inputs:
      - "crates/statecraft-run/src/session.rs"
      - "crates/statecraft-cli/src/application.rs"
      - "crates/statecraft-cli/src/dry_run.rs"
---

# 214: A new start keeps finished work that no candidate holds

## 1. Purpose

A provider can finish its work and the product can still refuse to take it over:
the check before the import fails, a call was refused during the attempt, or no
candidate can be built from the workspace. The attempt then ends without a
candidate, and the workspace is the only place with all the files the provider
made. What it committed lies in the attempt's own object folder too; what it did
not commit is nowhere else.

The next start of that run follows spec 093 section 3.2. If the provider had
committed, or the base has moved, it removes the workspace and prepares a new
one. The record names the attempt whose work was discarded, and nothing else of
it is kept. Nobody was asked, and starting a run again is what a person tries
first when it was refused.

## 2. Territory

The begin of an attempt in `crates/statecraft-run/`, and `run` with its dry run
in `crates/statecraft-cli/`. No unit is claimed. The change that builds this adds
the `extends` edges it needs.

## 3. Behavior

### 3.1 The refusal

Spec 093 section 3.2's second row removes a workspace whose branch head is not
the attempt's base. Before it does, the supervisor reads the run's record. If an
attempt since the workspace's current preparation ended with its provider
claiming `completed`, the start is refused:

- the word is `work-not-taken-over`, exit 2;
- nothing is appended, removed or started;
- the message names the attempt and says why its work was not taken over, where
  the record holds that;
- it then gives the safe way on first: copy the workspace, by its full path, to
  another place, for it is the only place with all the files;
- it names the flag of section 3.2 last, as what discards them.

Only the record is read. What the workspace holds is not looked at, since a
confined process wrote it. So a start can be refused where the provider had
changed nothing; the flag then costs one more command.

**A record that says `empty`.** Where an attempt's outcome records a candidate in
the state `empty` (spec 084 section 3.5), the product read the workspace then and
found the base's own tree. That attempt and every one before it are not counted:
none of their work was left. Only that recorded word does this. A missing,
unreadable or any other state counts, and the start is refused. The read leaves
out the files that the base ignores, so such files alone are not kept.

### 3.2 Discarding it

`run <path> <spec-id> --discard-work` goes on as spec 093 has it. The preparation
record gains `discardAsked: true`. Where section 3.1 would not refuse, the flag
changes nothing and is not an error, so a repeated command stays valid.

No other verb takes the flag. A retry (spec 048), a revision (spec 135) and a
start the host relays are refused with the same word. Discarding work is
done by a person at the machine that holds it. An unattended retry after such an
attempt therefore waits for that person.

For `loop run` this changes nothing. It starts no attempt again by itself: an
attempt that did not complete is `next: operator` (spec 083 section 3.5), so the
loop stops `operator-required` there today, and stops there again when it is
started again. That holds for an attempt that is `refused` for one refused call
as well. What a person then types is `run`, and only that meets this rule.

### 3.3 The dry run

`run --dry-run` reports the refusal as `run` gives it, and answers
`would-refuse`. With the flag it reports that the workspace would be removed.

### 3.4 What does not change

- A run with a candidate in force, and a rework: spec 093 section 3.5.
- An attempt that did not finish (interrupted, cancelled, failed, or refused with
  no claim of `completed`): its partial work is discarded as before, by
  the owner's decision (section 5).
- A start on a workspace that spec 093 leaves alone, because its branch head is
  still the attempt's base. The files in it stay and the new attempt works on.
- The import stays refused. This spec does not take the work over by itself.

### 3.5 What run says

An attempt can end `completed` and have no candidate: spec 084 section 3.5 leaves
the outcome alone when the build ends `empty`, `unreadable`, `base-differs` or
`not-built`. Today the record says so and the answer of `run` does not.

- **`--json`.** The answer gains `candidate`, the member of spec 084 section 3.6
  as the outcome records it. Where the outcome has none, the answer has none.
- **The text.** Where the state is not `committed` it says that there is no
  candidate, the state, and the record's `detail` where it has one. Unless the
  state is `empty` it then names the workspace and says to copy it before running
  again.

The outcome and the exit code stay as they are.

### 3.6 Scenarios

| Case | Required result |
|---|---|
| The provider committed and claimed `completed`, the import was refused, `run` again | `work-not-taken-over`, exit 2; the workspace, its branch and the record are as before |
| The same with `--discard-work` | A new attempt in a fresh workspace; the preparation record says that it was asked for |
| The provider committed and claimed `completed`, the attempt is `refused` for a refused call, `run` again | As the first row |
| The provider claimed `completed`, no candidate could be built, the base moved, `run` again | As the first row |
| The provider claimed `completed`, the record says `empty`, the base moved, `run` again | As spec 093: prepared afresh, no flag needed |
| The same, and a later attempt claimed `completed` and was not taken over | As the first row |
| The attempt ends `completed` and the workspace could not be read | Exit 0; `candidate.state` is `unreadable` in `--json`; the text gives the reason and the workspace |
| The attempt ends `completed` and nothing changed | Exit 0; `candidate.state` is `empty`; the text says so and names no folder to copy |
| The attempt ends `completed` with its candidate | `candidate.state` is `committed`; the text is as before |
| The provider was interrupted after a commit, `run` again | As spec 093: prepared afresh, no flag needed |
| The provider committed nothing and the base is the same | As spec 093: the workspace is left alone |
| A candidate is in force | As spec 093 |
| A retry, a revision and a relayed start, in the first row's state | The same word; nothing removed |
| `loop run`, in the first row's state | Stops `operator-required` before any start, as today; nothing removed |
| The dry run in the first row's state, without and with the flag | `would-refuse` with that word; the workspace would be removed. Nothing is removed in either |

## 4. Out of scope

- Taking the work over later, by a second import or from a copy.
- A place of the product's own where discarded workspaces are kept.
- What a copy of the workspace needs so that its commits can be read again.

## 5. Resolved decisions

**2026-12-31: refuse, rather than set the workspace aside.** Moving it to a
folder of its own would need no flag. But it would grow without a bound, and
nobody would be told that finished work lies there.

**2026-12-31: only the record decides.** Asking Git what a workspace holds means
reading a tree that a confined process wrote. The provider's claim is already in
the record, and it is what tells finished work from a dead attempt.

**2026-12-31 (owner's decision): partial work is discarded as today.** An attempt
that was interrupted or cancelled may also hold work worth keeping. Starting
again is the normal way on after an interruption, and a flag each time would soon
be typed without thought. Cost: that partial work is lost without a question.

**2026-12-31: three choices of the build.** The start is asked twice: once under
the run's lock before anything of the attempt is prepared, which is where the dry
run asks it, and once at the removal itself. `discardAsked` is written only where
the start would have been refused without the flag. A revision takes no flag, so
its refusal says, after the copy, to return the draft again: that starts a run of
its own, with a workspace of its own.

## Verification

```verify:cli
cargo test -p statecraft-run --locked
cargo test -p statecraft-cli --locked --test run_startup
cargo test -p statecraft-cli --locked --test run_dry_run
cargo test -p statecraft-cli --locked --test loop_run attempt_not_completed
```
