---
id: "156-witness-fixtures-leave-nothing-behind"
title: "The witness sidecar test fixtures leave no process behind and run no external program after their input closes"
status: approved
implementation: complete
created: "2026-12-12"
summary: >
  On 2026-12-12 one workspace run of witness_sidecar failed
  a_producer_blocked_past_the_ready_deadline_still_reaches_ready with Killed
  for Finished: the fixture's shell was still alive when the five second
  grace after its input closed ran out. The cause is not established. Two
  fixture properties make such a failure possible, and both are measured:
  three fixtures leave a sleep running for thirty seconds after their test
  kills the shell, and every finishing fixture starts cat after its ready
  line. This spec requires the fixtures to leave no process behind and to
  run only shell builtins after the ready line, with no deadline lengthened
  and no retry.
amends:
  - "013-supervised-wire-witness"
extends:
  # The witness sidecar test fixtures. Declared ahead of the code: see
  # section 5, 2026-12-14.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
depends_on:
  - "013-supervised-wire-witness"
  - "043-sidecar-ready-deadline"
obligations:
  - id: "R-1"
    kind: requirement
    text: "No process a witness_sidecar fixture starts outlives the test that started it: when the supervisor closes or aborts the sidecar, every process the fixture's script started has ended."
    anchor: "3-1-nothing-left-behind"
  - id: "R-2"
    kind: requirement
    text: "After a fixture's ready line, its script runs only shell builtins, so the time from its input closing to its exit does not depend on starting a process."
    anchor: "3-2-builtins-after-ready"
  - id: "R-3"
    kind: requirement
    text: "No start, ready or grace deadline in the witness_sidecar tests is lengthened, no assertion is weakened, and no test is retried."
    anchor: "3-3-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "witness_sidecar passes; a test records the processes a blocking fixture starts and finds none alive after close and after abort; a test reads every fixture's script and finds no external program after its ready line."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter/tests/witness_sidecar.rs"
---

# 156: The witness sidecar test fixtures leave nothing behind

## 1. Purpose

On 2026-12-12 a local `make code` on macOS failed one test in
`crates/statecraft-adapter/tests/witness_sidecar.rs`:
`a_producer_blocked_past_the_ready_deadline_still_reaches_ready`, termination
`Killed` where `Finished` was expected. The change under test did not touch
the sidecar. The test passed when rerun alone, the full workspace passed on
the next run, and CI passed.

`Running::close` drops the sidecar's input, reads to the terminal message,
and kills the process if it is still running five seconds later. `Killed`
therefore means the fixture's shell was alive five seconds after its input
closed. The fixture's remaining work was `cat >/dev/null` and two `printf`
lines.

The cause is not established. What was measured on the same day:

- Exec pressure alone did not reproduce it: 20 runs of the test under 48
  processes that loop starting `/usr/bin/true` all passed.
- 70 runs of the whole test binary, 40 of them under 32 such processes,
  all passed.
- Every run of the binary leaves three `sleep 30` processes, reparented to
  process 1, that live for thirty seconds. They come from the three fixtures
  that end in, or block on, `sleep 30` without `exec`. The test kills the
  shell, and its child keeps running. Each holds its own sidecar's input
  read end and output write end.
- No orphan was seen holding a pipe of another test in those 40 runs. The
  supervisor creates the input pipe with `std::io::pipe`. Where the platform
  sets close-on-exec after creating a pipe rather than atomically with it, a
  process spawned at that moment by another test's thread can inherit the
  write end. An inherited write end held by a thirty-second orphan would
  produce exactly this failure. That remains a hypothesis.

A test that depends on how quickly the machine starts a process, or that
leaves processes behind to meet the next test, is not deterministic. This
spec removes both conditions from the fixtures. It does not change the
supervisor.

## 2. Territory

This spec establishes no file. It amends spec 013, whose verification runs
these tests, with requirements on how their fixtures behave; spec 013's own
requirements do not change. The implementing change edits
`crates/statecraft-adapter/tests/witness_sidecar.rs`, which spec 004 owns,
and declares its additive `extends` edge on that crate; a draft declares
none.

## 3. Behavior

### 3.1 Nothing left behind

Every process a fixture's script starts has ended when `close` or `abort`
returns, or is ended by the test before it returns. A blocking step that
must outlive the shell's own work is the shell itself (`exec`) or is
waited for and killed with it. The three `sleep 30` fixtures are the known
cases; any other is held to the same rule.

### 3.2 Builtins after ready

After printing its ready line, a fixture reads its input to the end and
writes its output with shell builtins only (for example a `while read`
loop in place of `cat`). The steps before the ready line are unchanged,
because the start and ready deadlines bound them and spec 043's tests
measure them.

### 3.3 What does not change

The supervisor in `crates/statecraft-adapter/src/witness/`, every deadline
and grace a test sets, every assertion, and the confined tests in
`crates/statecraft-cli/tests/witness_sidecar_confinement.rs`.

## 4. Out of scope

- The supervisor ending a real sidecar's descendants on abort (a process
  group). A sidecar that forks would leave children today; that is a
  product change for spec 013 to decide.
- Proving the cause of the 2026-12-12 failure.

## 5. Resolved decisions

**2026-12-13 (owner's decision): ratified without a proven cause.** Former
section 6 item 1. The owner took the recommendation: both fixture
properties are measured defects, neither change loosens a test, and if the
failure recurs after this spec is built, its cause is elsewhere and is
diagnosed then, with these two ruled out.

**2026-12-13 (owner's decision): this spec is spec 083's run to
`merged`.** Former section 6 item 2. The owner took the recommendation: the
loop builds it, and nobody builds it by hand first.

**2026-12-14: the `extends` edge is declared ahead of the code.** Section 2
has the implementing change declare the edge on `crates/statecraft-adapter/`.
This spec is built by `loop run` (spec 083), and a candidate that adds an
`extends` edge to its own spec is an authority change that stops the loop
(spec 083 section 3.15), so the edge is on `main` before the run. It is the
edge section 2 names and no other; what the spec requires is unchanged.

**2026-12-16: built by hand from the loop's candidate.** The loop run of
2026-12-14 (`loop-1797268622-54603`) produced candidate 6effea3c, whose
suite passed and whose delivery check failed for want of an authoring edit
to this spec; the run of 2026-12-16 (`loop-1797409154-27268`) made no new
attempt and re-read that verdict. The candidate's change to
`witness_sidecar.rs` is taken as it stands, reviewed, with this entry as
the authoring edit. Fixtures that block after ready `exec` their `sleep`,
so ending the shell ends everything the script started (R-1); finishing
fixtures drain their input with `while read`, a builtin, instead of `cat`
(R-2); no deadline, assertion or retry changes (R-3). Three tests carry
V-1: `a_blocking_fixture_leaves_no_process_after_close`,
`a_blocking_fixture_leaves_no_process_after_abort` and
`no_finishing_fixture_runs_an_external_program_after_ready`.

## 6. Open for the owner

1. **Ratify without a proven cause.** Closed by the owner on 2026-12-13
   (section 5). Recommendation: yes. Both properties
   are measured defects in the fixtures, neither change loosens a test, and
   together they remove the two mechanisms that can produce the failure;
   consequence: if the failure recurs after this, the cause is elsewhere and
   is diagnosed then, with these two ruled out.
2. **This spec as spec 083's run to `merged`.** Closed by the owner on
   2026-12-13 (section 5). Recommendation: yes; it is
   one test file, its suite launches nothing but shell fixtures, and its
   candidate needs no reserved act to land; consequence: its build is the
   loop's evidence and nobody builds it by hand first.

## Verification

`witness_sidecar` passes; a test records the processes a blocking fixture
starts and finds none alive after `close` and after `abort`; a test reads
every fixture's script and finds no external program after its ready line.

Each line is one command.

```verify:cli
cargo test -p statecraft-adapter --locked --test witness_sidecar
```
