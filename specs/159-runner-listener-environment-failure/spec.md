---
id: "159-runner-listener-environment-failure"
title: "Setup profile revision 46: a hosted runner that already holds a declared listener fails the code job at once as an environment failure, and the boundary check is unchanged"
status: approved
implementation: pending
created: "2026-12-14"
summary: >
  Amends spec 058's code job. A hosted Linux runner sometimes starts with a
  root TCP listener on port 443; the Linux boundary (spec 004 section 3.18)
  correctly refuses to launch beside it, and twelve acceptance_script cases
  fail after a thirteen-minute build, which ejects a pull request from the
  merge queue with a failure that reads as the change's. Revision 46 lets a
  repository declare the runner conditions its tests refuse; the code job
  then reads the runner's socket tables before it builds, and a declared
  condition fails the job at once, named as an environment failure with the
  rerun as its remedy. Nothing is skipped and the boundary check is not
  stubbed or narrowed.
amends:
  - "058-ci-throughput-profile"
extends:
  # Section 2: the statecraft-ci.yml template, the setup parameter, the
  # revision and its obligation line, and the tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "004-execution-adapter"
  - "058-ci-throughput-profile"
obligations:
  - id: "R-1"
    kind: requirement
    text: "When the setup file declares ci.code.environment, the rendered code job runs an environment step before any build step; the step reads /proc/net/tcp and /proc/net/tcp6 and fails the job if a socket in state LISTEN holds a declared port, whatever its owner."
    anchor: "3-1-the-environment-step"
  - id: "R-2"
    kind: requirement
    text: "The failing step writes one error annotation titled environment failure that names the table, the port and the owning UID, says the runner, not the change, failed, and gives rerunning the failed job as the remedy; a step that cannot read a table fails the same way with the read error."
    anchor: "3-2-what-it-reports"
  - id: "R-3"
    kind: requirement
    text: "When the code job fails after the environment step passed, a final step that runs only on failure reads the same tables and, if a declared condition now holds, writes the same annotation, so a listener that started during the job is named; it never turns a failure into a pass."
    anchor: "3-2-what-it-reports"
  - id: "R-4"
    kind: requirement
    text: "The step changes no test, no boundary rule and no check's verdict: a run the step passes judges exactly as revision 45 does, and a declared condition never makes any check pass or be skipped."
    anchor: "3-3-what-it-does-not-change"
  - id: "R-5"
    kind: requirement
    text: "A setup file without ci.code.environment renders revision 46 with no environment step, byte for byte as revision 45 apart from the revision header and identity."
    anchor: "3-4-the-revision-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "Rendered revision 46 with ci.code.environment [443]: the step fails on a tcp or tcp6 table fixture holding a LISTEN socket on port 443 (owner 0 and owner of the runner user), passes on one with port 443 only in ESTABLISHED state and on one with LISTEN only on other ports, fails on an unreadable or malformed table, and writes the annotation text R-2 names; the failure-only step annotates in the same fixtures; without the key no step is rendered; revision 45 rebuilds from revision 46 by exact string swaps."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
---

# 159: A runner that holds a declared listener is an environment failure

## 1. Purpose

On Linux the execution adapter refuses to launch while the host has a TCP
listener on port 443 (spec 004 section 3.18, `listener_in` in
`crates/statecraft-adapter/src/boundary/linux.rs`), because a confined child
could reach it. That rule is correct and stays as it is.

Some GitHub-hosted Linux runners start with such a listener, owned by root.
On those runners the `code` job builds for about thirteen minutes and then
twelve `acceptance_script` cases fail with `host tcp listener on port 443,
UID 0`. It ejected #749 and #751 from the merge queue on 2026-12-13 (2 of
the 30 runs before them), and the failure reads as the change's own. The
cure is a rerun on another runner.

The owner ruled on 2026-12-14: a CI preflight reports the condition as an
environment failure; the security control is kept, and pinning a runner
image is rejected as brittle.

## 2. Territory

This spec establishes no file. The implementing change edits the profile
template, its setup-file schema and its revision table in
`crates/statecraft-home/`, declaring its additive `extends` edge on that
crate; a draft declares none. Re-rendering this repository's workflow at
revision 46 is a change to its authority set and a reserved act.

## 3. Behavior

### 3.1 The environment step

The setup file gains an optional key, `ci.code.environment`: a list of TCP
port numbers the repository's tests refuse a listener on. This repository
declares `[443]`. When the key is present the rendered `code` job runs one
step, `Check the runner environment`, after checkout and before the spec-spine
install, the cache restore and the build. It runs only on Linux runners.

The step reads `/proc/net/tcp` and `/proc/net/tcp6` with the same reading
`listener_in` uses: the local port is the hexadecimal after the last colon of
the second field, the state is the fourth field, `0A` is LISTEN, and the
owner is the eighth field. A LISTEN socket on a declared port fails the
step, whoever owns it. A table that cannot be read, or a line with fewer
than eight fields, fails the step too, as the boundary's check does.

The step is in the `code` job itself, not in the `preflight` job, because
each job gets its own runner: only the runner that runs the tests can say
what that runner holds.

### 3.2 What it reports

A failing step writes one `::error title=environment failure::` annotation,
for example:

```text
environment failure: this runner has a tcp listener on port 443 (UID 0) before the build. The Linux boundary refuses to launch beside it (spec 004 section 3.18), so the acceptance cases would fail for the runner, not for this change. Rerun the failed job.
```

and exits 1. The job fails in about a minute instead of thirteen, and the
`ci-gate` summary and the merge queue show the job as failed, as any failure.

A listener can also start after the step has read the tables. A last step
that runs only when the job has failed reads the tables again and, if a
declared condition now holds, writes the same annotation with `during the
job` for `before the build`. It never changes the job's result.

### 3.3 What it does not change

Revision 46 adds a check before the build; it removes none. The boundary
rule, its tests and the acceptance cases run unchanged on every runner the
step passes. No test is skipped or stubbed, no runner image is pinned, and
nothing reruns a job by itself: the rerun stays the operator's act, as
today.

### 3.4 The revision and the upgrade

`github-actions-rust` revision 46 builds on revision 45 (spec 158). A setup
file without `ci.code.environment` renders no environment step. As spec 024
section 3.7, the upgrade is judged by the base's workflow, so the change that
adopts revision 46 is not judged by the step it adds.

## 4. Out of scope

- The same-user UDP listener rule of section 3.18. It has not failed a
  hosted run; section 6 asks whether to declare it too.
- Rerunning a failed job automatically.
- Any other runner condition, and macOS runners.

## 5. Resolved decisions

- 2026-12-14, owner's decision: a CI preflight reports a runner's port 443
  listener as an environment failure; the boundary check is kept unchanged;
  pinning a runner image is rejected as brittle.

**2026-12-14 (owner's decision): an opt-in key.** Former section 6 item 1.
The owner took the recommendation: `ci.code.environment`, absent by
default, so repositories on the shared profile whose tests do not refuse a
listener are not failed by one.

**2026-12-14 (owner's decision): no UDP rule now.** Former section 6 item 2.
The owner took the recommendation: revisit if a hosted run ever fails on a
same-user UDP listener.

**2026-12-14 (owner's decision): no automatic rerun.** Former section 6
item 3. The owner took the recommendation: the rerun stays the operator's
act, and the annotation keeps the count of runner faults visible.

**2026-12-16: the key's shape, the reading, and where the repeat stands.**
`ci.code.environment` is a list of 1 to 16 distinct port numbers from 1 to
65535; an empty list, a duplicate or any other value refuses the plan, and
so does the key beside an external `ci.code`, whose workflow replaces the
managed code job (as spec 069 refuses `ci.code.free_disk` there). The ports
are recorded in the policy as `parameters.codeEnvironment`, absent when none
is declared. The step stands immediately after checkout, before the gate is
read at the base, and runs on every event on a Linux runner, a post-merge
push included. Each line after a table's header is read as `listener_in`
reads it: a line without eight fields, a port that is not one to four
hexadecimal digits or an owner that is not a number is malformed and fails
the step; the first LISTEN socket on a declared port writes the one
annotation. The profile is shared, so the annotation names the setup key
rather than spec 004: `environment failure: this runner has a tcp listener on
port 443 (UID 0) before the build. The runner, not this change, failed:
ci.code.environment declares the ports this repository's tests refuse to run
beside a listener on, so they would fail for the runner. Rerun the failed
job.` The failure-only repeat is the code job's last step, conditioned on
`failure()` and on the first step's outcome being `success`, and it runs the
same reading with `during the job`.

**2026-12-17: the loop run on this spec stopped short; this spec is built by
hand.** Loop invocation `loop-1797504524-90287` (Claude Code 2.1.345, base
`6524c228`) stopped `operator-required, attempt-not-completed`: attempt 1 was
refused `gate-bypassed` for three governed calls the provider rejected before
its hooks. One is `unknown-tool` for `bash`, whose 2.1.345 error line carries
a trailing hint (`Tool names are case-sensitive: call Bash instead.`) that
spec 115's exact line does not admit; two are `Edit` refusals for repeated
text, class `other` with the note `file_refusal`, a shape no rule lists. No
acceptance ran, so the in-accept delivery check stays unmeasured by this run.
No further run is started on this spec; this implementation is the one
carried to review, and the candidate the attempt left is not used.

## 6. Open for the owner

1. **Opt-in key.** Closed by the owner on 2026-12-14 (section 5).
   Recommendation: `ci.code.environment`, absent by
   default; consequence: repositories on the shared profile whose tests do
   not refuse a listener (spec-spine, rustev) are not failed by one.
2. **The UDP rule.** Closed by the owner on 2026-12-14 (section 5).
   Recommendation: not now; revisit if a hosted run ever
   fails on a same-user UDP listener.
3. **Automatic rerun.** Closed by the owner on 2026-12-14 (section
   5). Recommendation: no; a job that reruns itself needs
   a write token in the workflow and hides how often the runner is at fault.
   The annotation keeps the count visible.

## Verification

Rendered revision 46 is run against `/proc/net` table fixtures: a LISTEN
socket on port 443 in `tcp` or `tcp6` fails with the R-2 text; port 443 only
as ESTABLISHED, or LISTEN only on other ports, passes; an unreadable or
malformed table fails; the failure-only step annotates in the same fixtures;
without the key no step is rendered; revision 45 rebuilds from revision 46.

Each line is one command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows revision_forty_six_renders_the_environment_steps_only_under_the_parameter
cargo test -p statecraft-home --locked --test setup_workflows the_environment_step_fails_on_a_declared_listener_and_passes_otherwise
cargo test -p statecraft-home --locked --test setup_workflows revision_forty_six_refuses_a_malformed_environment_and_an_external_code_selection
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_five_project_upgrades_to_revision_forty_six
```
