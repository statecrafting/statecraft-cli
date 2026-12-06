---
id: "113-profile-closed-pipe"
title: "Setup profile revision 36: no rendered script writes into a pipe its reader has closed"
status: approved
implementation: complete
created: "2026-12-06"
summary: >
  Amends specs 002, 044 and 060. The policy-isolation guard pipes the changed
  paths into readers that stop early: `grep -q` at its first match, a while
  loop that breaks at its first line. When the list outlasts the reader, the
  shell's `printf` meets a closed pipe and prints `printf: write error:
  Broken pipe` (dash: `I/O error`) on standard error. The guard's answer is
  unchanged, but its output is not, and the suite compares whole outputs, so
  it flakes. The AI review, the CI gate's failure summary and the pin check
  have the same shape. Revision 36 gives every such reader its whole input or
  no pipe at all, with every answer unchanged.
amends:
  - "002-environment-lifecycle"
  - "044-supply-chain-profile"
  - "060-ci-failure-summary"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
depends_on:
  - "002-environment-lifecycle"
  - "044-supply-chain-profile"
  - "060-ci-failure-summary"
  - "110-profile-tool-arch"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The policy-isolation guard's standard output and exit are revision 35's for every pair of revisions it is given, and its standard error is revision 35's apart from the write errors this revision removes."
    anchor: "3-1-the-guard"
  - id: "R-2"
    kind: requirement
    text: "No pipe in a rendered script has a reader that stops before its writer has written everything: no grep -q, no head, no grep whose output is discarded, no while loop that breaks, and no awk program that exits before its END rule, unless it runs under the guard's drained, which then reads the rest; so no writer meets a closed pipe and standard error carries no write error, whether the caller's SIGPIPE disposition is the default or ignored."
    anchor: "3-2-the-rule"
  - id: "R-3"
    kind: requirement
    text: "The AI review's refusal, transient and network tests, its skip-notice test, the CI gate's failure summary and the pin check read here-strings, a here-document or their input to the end; each gives the answer its text calls for however long that text is, where revision 35 could, under pipefail, read a matching text as not matching; gate.sh and install-spec-spine.sh were checked and have no such pipe."
    anchor: "3-3-the-other-scripts"
  - id: "R-4"
    kind: requirement
    text: "Every plan carries a revision 36 line among its obligations; a revision 35 project upgrades in one ordinary plan in which the four scripts are the only templates that change beyond the revision and identity they name; no required remote check and no branch-protection authority changes."
    anchor: "3-4-the-plan-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "On a change whose path list is more than a pipe holds, revision 35's guard prints a write error with SIGPIPE ignored and revision 36's prints none under either disposition, with revision 35's output and exit; the guard answers as revision 35's on every branch shape and refusal; a long provider error is classified by its first line; a long job log yields its first five lines; an unreadable workflow ends the pin check with 4 alone; no rendered script pipes into an early reader; a revision 35 project upgrades."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/guard-policy-files.sh"
---

# 113: Setup profile revision 36: no rendered script writes into a pipe its reader has closed

## 1. Purpose

The policy-isolation guard (spec 044 section 3.3) tests membership with
`printf '%s\n' "$changed" | grep -qx spec-spine.toml`, and its owning-spec
loop (spec 072) reads the changed paths from a pipe and breaks at the first
line when no policy path changed. `grep -q` exits at its first match and the
loop at its first line, while `printf` may still be writing: macOS `/bin/sh`
(bash) flushes `printf` a line at a time, and a list longer than a pipe holds
blocks any writer. The write then fails with `EPIPE`. Measured on 2026-12-06
with 1,500 changed paths: revision 35's guard printed `printf: write error:
Broken pipe` on every run under macOS `/bin/sh`, with the default SIGPIPE
disposition and with SIGPIPE ignored, and dash printed `printf: printf: I/O
error` with SIGPIPE ignored. The exit and standard output were right each
time. With a short list the same race fires now and then, which is how
`the_policy_guard_answers_as_revision_thirty_where_dot_statecraft_derived_is_declared`
flaked: it compares the whole output of two guards.

## 2. Territory

This spec establishes no file. It changes the four script templates under
`crates/statecraft-home/profiles/github-actions-rust/scripts/` named in
section 3, the revision and its obligation line in
`crates/statecraft-home/src/setup.rs`, and the tests under
`crates/statecraft-home/tests/`, all under the `extends` edge on
`crates/statecraft-home/`.

## 3. Behavior

### 3.1 The guard

The guard's answer is revision 35's: the same standard output and exit for
every pair of revisions, including every refusal. Its standard error differs
only in carrying no write error. Each early reader changes as follows:

- the two membership tests (`spec-spine.toml` among the changed paths, a path
  dependency among the new-crate candidates) become `listed`, a `case` match
  of one exact line against the text, which reads no pipe;
- the owning-spec loop `continue`s instead of breaking when no policy path
  changed, so it reads every line and still prints nothing;
- the six awk programs fed by `git show` that exit at a first match or at
  the end of a front matter run under `drained`, which runs the program and
  then reads the rest of its input, returning the program's status.

### 3.2 The rule

No rendered script pipes into a reader that stops before its writer is done.
A reader that answers early reads the rest of its input, or the input reaches
it without a pipe (a here-string, a here-document, a `case` match). A reader
that stops on a failure of its own is outside this rule: the script reports
that failure as it did. The rule holds whether the caller leaves SIGPIPE at
its default or ignores it, as a CI runner or a parent process may.

### 3.3 The other scripts

- `ai-review.sh`: the refusal and transient tests read the provider's error
  from a here-string; the network test keeps the lines that name an errno,
  then tests those for the context; the skip-notice test reads the thread
  from a here-string. Under `pipefail`, revision 35 read a match on an early
  line of a long text as no match, because the writer then failed.
- `ci-gate.sh`: the failure summary takes a log's first five matching lines
  with `sed -n '1,5p'`, which reads to the end, and the annotation's first
  line by parameter expansion.
- `verify-action-pins.sh`: the file list reaches the checking subshell as a
  here-document, so an early exit 4 leaves no writer behind.
- `gate.sh` and `install-spec-spine.sh` were checked: each early-exiting
  awk reads a file, and each pipe's reader reads to the end. Neither changes.

### 3.4 The plan and the upgrade

Every plan carries a `revision 36:` line among its obligations. A revision 35
project upgrades in one ordinary plan: the four scripts are replaced, every
other managed file keeps its bytes apart from the revision and identity it
names, and a recorded parameter is kept. It changes no required remote check
and no branch-protection authority.

## 4. Out of scope

- A writer that is not the script's own: what `git`, `jq` or `gh` print on a
  closed pipe. Each reader here reads to the end, so none meets one.
- Other repositories' adoptions of revision 36.

## 5. Resolved decisions

**2026-12-06: drain, not rewrite, the guard's awk programs.** Running each
program unchanged under `drained` keeps its text and its answer byte for
byte; rewriting each `exit` as a flag would change six programs to remove a
write `git` already survives silently.

**2026-12-06: the comparison with a retained guard ignores its write
errors.** The suite compares revision 36's guard with retained revisions 30,
31 and 35, which keep this defect. A line of the form `printf: write error:
Broken pipe` or `printf: printf: I/O error` is removed from the retained
guard's standard error before the comparison; revision 36's output is
compared whole, and a separate test asserts its standard error is empty.

**2026-12-06: revision 35's scripts are reconstructed, not captured.** The
tests undo revision 36's edits on the registered templates and check each
result against the SHA-256 of the template on main at c1c365599, instead of
committing four captured scripts of about 2,100 lines.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --test setup_workflows the_policy_guard_writes_no_write_error_whatever_the_sigpipe_disposition
cargo test -p statecraft-home --test setup_workflows the_policy_guard_answers_as_revision_thirty_five_on_every_branch_shape
cargo test -p statecraft-home --test setup_workflows ai_review_classifies_a_long_provider_error_by_its_signal
cargo test -p statecraft-home --test setup_workflows the_failure_summary_reads_a_long_log_to_the_end
cargo test -p statecraft-home --test setup_workflows the_pin_check_stops_on_an_unreadable_file_with_no_write_error
cargo test -p statecraft-home --test setup_workflows no_rendered_script_pipes_into_a_reader_that_stops_early
cargo test -p statecraft-home --test setup_upgrade a_revision_thirty_five_project_upgrades_to_revision_thirty_six
```
