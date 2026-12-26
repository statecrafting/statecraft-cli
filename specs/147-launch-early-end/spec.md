---
id: "147-launch-early-end"
title: "A supervised child that ends before its first event leaves its exit and a bounded error tail, the version fact reports a provider that cannot start, and a loop stop for an attempt that did not complete names why and the next verb"
status: approved
implementation: in-progress
created: "2026-12-11"
summary: >
  Amends specs 002, 094 and 109. On 2026-12-11 a run's provider could not be
  executed inside the macOS boundary, because the path it resolved through
  lay in the protected product home. The attempt was refused
  startup-admission with one fact: the event stream ended after 0 events.
  The child's exit status and its error stream, which named the failed exec,
  were discarded; doctor had reported the boundary self-test as passed,
  because it runs a fixed probe and never the provider; and a later loop run
  stopped attempt-not-completed without saying why or what to do. This spec
  keeps the exit and a bounded tail of the error stream of a child that ends
  before its first event, makes the run-path version fact report a provider
  that could not start inside the boundary, has run refuse before an attempt
  is spent in that case, and gives the loop stop a detail and a next verb.
amends:
  - "002-environment-lifecycle"
  - "094-run-dry-run-and-run-path-doctor"
  - "109-loop-stop-details"
depends_on:
  - "002-environment-lifecycle"
  - "004-execution-adapter"
  - "083-loop-driver"
  - "094-run-dry-run-and-run-path-doctor"
  - "109-loop-stop-details"
  - "138-acceptance-suite-detail"
extends:
  # Section 3.1: the supervisor keeps the exit and the error stream's end.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  - { spec: "055-codex-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-codex/" }, nature: additive }
  # Section 3.1: the launch record's `earlyEnd`, the tail file and its reading.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # Sections 3.2 to 3.4: the version fact, `run`'s refusal and the loop's stop.
  # Section 3.1: `startup show --output stderr`.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "When a supervised child's event stream ends with no event read, the attempt's launch record carries earlyEnd with exit (the exit code, or the signal that ended the child) and stderr holding bytes (the stream's whole length), kept (the length of the tail kept, at most 4096) and sha256 of the kept bytes; the kept bytes are written to a file beside the attempt's launch records before the record is written, and the refusal's reason text names the exit."
    anchor: "3-1-the-early-end"
  - id: "R-2"
    kind: requirement
    text: "In the run-path report of spec 094, adapterVersion reads refused, with the exit and the first line of the error output, when the version query run inside the boundary does not exit 0; it reads absent only when the query exits 0 and names no version."
    anchor: "3-2-the-version-fact-says-the-provider-did-not-start"
  - id: "R-3"
    kind: requirement
    text: "run refuses provider-not-executable, exit 2, when that query does not exit 0, before the attempt's intent is appended, so no attempt is spent; the workspace preparation and its boundary-preparation records remain. run --dry-run lists the check as deferred to doctor."
    anchor: "3-3-run-refuses-before-an-attempt-is-spent"
  - id: "R-4"
    kind: requirement
    text: "When loop run stops operator-required, attempt-not-completed, and the run's latest attempt ended refused or failed, the stop's detail is the refusal or failure word the attempt's outcome records; and loop run's human output for every attempt-not-completed stop ends with one line naming the verb that starts a new attempt of that run."
    anchor: "3-4-the-loop-stop"
  - id: "I-1"
    kind: invariant
    text: "No byte of the error stream is written into the run record, a receipt or any artifact a verb submits; the error stream of a child that produced at least one event is discarded as before; no attempt is retried by any verb; the protected set of spec 004 section 3.18 and the boundary's rules are unchanged; a tail file that is missing or whose bytes do not match the recorded digest is reported as such and never printed."
    anchor: "3-5-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "A supervised fixture that writes to its error stream and exits 71 with no event leaves earlyEnd with that exit and a tail whose digest matches the file; a fixture that emits one event leaves none. A provider path that the boundary cannot execute reads adapterVersion refused in doctor, run --dry-run lists the check as deferred to doctor, and run refuses provider-not-executable with no attempt intent appended. A loop over a refused attempt stops with the refusal word as its detail and prints the run verb."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter/src/supervisor.rs"
      - "crates/statecraft-cli/src/adapters.rs"
      - "crates/statecraft-cli/src/run_path.rs"
      - "crates/statecraft-cli/src/loop_run.rs"
---

# 147: An attempt that ends before its first event says why

## 1. Purpose

On 2026-12-11 a loop run on spec 145 stopped at its first step. The provider
had been placed first on `PATH` through a symbolic link inside the product
home, which spec 004 section 3.18 rule 2 makes unreadable to the supervised
process. On macOS the launch is `sandbox-exec -p <profile> <program>`, and
`sandbox-exec` could not execute the program: it printed `execvp() of
'<path>' failed: Operation not permitted` and exited 71.

Three things then hid the cause:

1. The supervisor gives the child's error stream to the null device
   (`crates/statecraft-adapter/src/supervisor.rs`, `spawn_supervised`) and
   records no exit status for a stream that ends without a result. The
   launch record held `streamError: event stream ended after 0 event(s) with
   no result event`, and the refusal read `startup-admission`, "no
   SessionStart response in this attempt's stream".
2. `doctor` had reported `boundarySelfTest` present with the same `PATH`.
   The self-test (`Boundary::self_test`) runs a fixed probe under the
   policy; it never executes the provider. The version query does run inside
   the boundary, in `doctor` and in every launch, but `probe_confined`
   (`crates/statecraft-cli/src/adapters.rs`) turns an exit other than 0 into
   "no version". `doctor` then says the query "answered and reported no
   version", and the launch goes on.
3. A second `loop run` stopped `operator-required, attempt-not-completed`
   with no detail. Spec 083 section 3.15 rightly has the loop retry nothing,
   and spec 109 gives this stop a detail only for an expired question.

The cause was found by reproducing the launch by hand. A person at a
terminal, or at the platform's surface, had nothing to go on but "run again",
which would have failed the same way and spent another attempt.

## 2. Territory

This spec establishes no file. It changes the supervisor in
`crates/statecraft-adapter/`, the launch record and its reader in
`crates/statecraft-home/`, the run-path facts and `run`'s admission in
`crates/statecraft-cli/` and `crates/statecraft-environment/`, and the loop's
stop detail in `crates/statecraft-cli/` and `crates/statecraft-loop/`. The
implementing change declares its `extends` edges on those units; a draft
declares none.

## 3. Behavior

### 3.1 The early end

An **early end** is a supervised child whose event stream reaches its end
with no event read.

1. The supervisor reads the child's error stream into a ring of the last
   4096 bytes and counts every byte. It keeps nothing else of it.
2. On an early end the launch record of spec 002 section 3.37 carries

   ```
   earlyEnd: { exit: { code: <n> } | { signal: <n> },
               stderr: { bytes, kept, sha256 } }
   ```

   `stderr` is absent when the stream was empty. The kept bytes are written
   to `stderr.tail` beside the attempt's launch records, mode `0600`, before
   the record is written, as spec 138 section 3.2 does for a suite check.
3. The refusal's reason text, and `startup show`, name the exit: "the child
   exited 71 before its first event", or the signal. `startup show` prints
   the tail file's path, and its bytes only with `--output stderr`, and then
   only when their digest matches the record.
4. A child that produced at least one event has no `earlyEnd`, and its ring
   is dropped. The provider's error stream during a working session is not
   kept, because it is unbounded in kind and may quote what the session read.

### 3.2 The version fact says the provider did not start

`doctor`'s `adapterVersion` (spec 094 section 3.5) is the version query, run
inside the boundary under the policy the launch uses. Its states become:

| State | When |
|---|---|
| `present` | The query exits 0 and names a version. |
| `absent` | The query exits 0 and names no version. |
| `refused` | The query does not exit 0, times out or leaves a process running. The reason holds the exit, or the signal, and the first line of the error output. |
| `unknown` | The executable does not resolve, or the boundary could not be prepared, as today. |

The query sends nothing to the provider and reads no credential.

### 3.3 `run` refuses before an attempt is spent

A launch already runs that query before the attempt's intent is appended.
When it reads `refused`, `run` answers `refused`, `provider-not-executable`,
exit 2, with the same reason. No attempt is spent. The workspace is prepared
by then, and its `boundary-preparation` records remain on the chain. A query
that names no version does not refuse here; what a run may do with an
unnamed version stays as it is.

`run --dry-run` starts nothing inside the boundary (spec 094 section 5). It
lists the check as deferred, "`doctor` runs it", as it does the self-test.

### 3.4 The loop stop

1. Spec 109 section 3.2 gave `attempt-not-completed` a detail for one case.
   It gains a second: when the run's latest attempt ended `refused` or
   `failed`, the detail is the refusal or failure word its outcome records
   (`startup-admission`, for the stop of section 1). It is read from the
   record; where the outcome holds no word there is no detail.
2. `loop run`'s human output for an `attempt-not-completed` stop ends with
   one line: `a new attempt is: statecraft-cli run <path> <spec>`. The loop
   still starts none; spec 083 section 3.15 is unchanged. The `--json`
   answer carries the same as `nextVerb`, an array of the arguments.

### 3.5 What does not change

- No verb retries an attempt. A new attempt is a person's `run`.
- The protected set and every rule of the boundary. A provider that cannot
  be executed is still not executed; it is now said so before the attempt.
- A dry run still starts nothing inside the boundary (spec 094 section 5).
- The run record: `earlyEnd` is in the launch record, and no error byte
  enters the chain, a receipt or anything submitted.
- `boundarySelfTest`, and every other run-path fact but `adapterVersion`.

## 4. Out of scope

- Keeping the error stream of a child that produced events.
- An automatic retry of any kind, in the loop or in `run`.
- Admitting a provider path inside the product home.
- The same question for the acceptance suite's programs (spec 138 keeps
  their output).

## 5. Resolved decisions

**2026-12-11: the cause is measured, not inferred.** Under a profile that
denies reads of the product home, the provider reached through a symbolic
link inside it fails with `execvp() ... Operation not permitted`, exit 71;
the same binary reached through a link outside it answers its version.
Run `145-review-derived-exclusions`, attempt 1, is the record.

**2026-12-23: sections 3.2 and 3.3 corrected against the code.** The first
draft said the version query runs outside the boundary and added a second
fact, `providerExecutable`, to run it inside. It already runs inside. That
name is also a dry-run step with another meaning, that the path resolves. So
the existing fact is repaired and none is added. The first draft also said
`run` refuses with nothing prepared; the workspace and its records come
before the query, and only the attempt is not spent.

**2026-12-11: the tail is a file on the host.** As spec 138 decided for
suite output: bounded, digested in the record, never in the chain.

**2026-12-25 (owner's decision, "go with all your recommendations").** Items 1 to 4
of section 6 as recommended: `run` refuses, the tail is 4096 bytes, the
existing version fact is repaired, and a dry run leaves the check to `doctor`.
Cost: a provider whose version query fails for another reason is refused too.

**2026-12-25 (built): sections 3.2 to 3.4.** Section 3.1 came with a
change of its own. What the text left open:

- A query that starts no process at all is `refused` too. On Linux the
  boundary's failed exec shows as that and not as an exit.
- A program the boundary does not resolve is `unknown`, as the table says; it
  read `refused` before.
- The refusal word of section 3.4 is the guard the attempt's accounting names,
  which is recorded with the outcome. Where a provider's denial of one call and
  a guard that refused the attempt are both counted, the guard is named. The
  failure word is the terminal reason the outcome records, or else the terminal
  event's subtype. Only a single word is taken, never a sentence.
- The dry run's step is `providerVersion`.

**2026-12-26 (built): section 3.1.** What the text left open:

- A stream that ends after output no event could be read from is an early end
  too. One the deadline or this product stopped is not: it did not end by
  itself.
- The error stream is read until it closes. A process that left the child's
  group can hold it open, so the wait for it is bounded, and the record then
  counts what was read by that time.
- A tail that cannot be written leaves no launch record, as spec 138 has it for
  a suite check, and `run` reports that its evidence was not stored.
- `startup show --output stderr` answers as `review show --output` does: exit 0
  with the bytes, `no-output` where nothing was kept, a finding where the file
  is missing or is not the recorded one, and with `--json` the record alone.
- A project with no manifest has no launch record, so nothing is kept for it.

## 6. Open for the owner

Nothing is open: items 1 to 4 are answered in section 5 and kept as written.

1. **Refuse in `run` (section 3.3), or report only.** Recommendation:
   refuse. The query already runs at every launch, so it costs nothing more,
   and without it the fault is found only after an attempt is spent.
   Consequence: a provider whose version query fails for another reason is
   refused too.
2. **The tail's bound.** Recommendation: 4096 bytes. The message that names
   a failed exec is one line; spec 138's 16384 is sized for test output.
3. **A repaired fact or a new one (section 3.2).** Recommendation: repair
   `adapterVersion`. A second fact would run the same query and report the
   same thing under a name already in use.
4. **What the dry run says (section 3.3).** Recommendation: deferred to
   `doctor`. The alternative ends spec 094's promise that a dry run starts no
   probe under the boundary.

## Verification

Each line is one command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-adapter --locked --test early_end an_early_end_keeps_
cargo test -p statecraft-cli --locked --test run_path_provider adapter_version_
cargo test -p statecraft-cli --locked --test loop_stop_detail a_refused_attempt_stop_
```
