---
id: "220-job-time-limits"
title: "Setup profile revision 56: every job of the CI workflow ends by a time limit, and a job that the limit ended is red in ci-gate"
status: approved
implementation: in-progress
created: "2027-01-02"
summary: >
  Amends spec 058's workflow. Only the AI review's job has a time limit today, so a
  job that hangs runs until GitHub ends it after six hours, and holds a self-hosted
  runner for as long. Revision 56 gives the code job 120 minutes, which a project can
  change with a setup parameter, and the profile's other jobs 20. A job that the limit
  ended is a failure at ci-gate and never a skip.
amends:
  - "058-ci-throughput-profile"
extends:
  # The CI workflow, its parameter, the revision and their tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "058-ci-throughput-profile"
  - "061-review-call-stall"
  - "159-runner-listener-environment-failure"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The rendered code job has timeout-minutes 120, or the value of the setup parameter ci.code.timeout_minutes, a whole number from 5 to 360; any other value refuses the plan, and so does the parameter beside an external ci.code."
    anchor: "3-1-the-code-job"
  - id: "R-2"
    kind: requirement
    text: "Every other job of the rendered CI workflow that runs steps has timeout-minutes 20, with no parameter, review-exception only once it is measured that the wait for its approval does not count; a job that calls a reusable workflow has none."
    anchor: "3-2-the-other-jobs"
  - id: "R-3"
    kind: requirement
    text: "ci-gate blocks when a job that is required for the event ended cancelled or timed_out, for each job that has a limit and on every event, and never reads such a result as a skip that the rules admit."
    anchor: "3-3-what-ci-gate-reads"
  - id: "V-1"
    kind: verification
    text: "Rendered revision 56 has the limit of section 3.1 or 3.2 on each job with steps and none on a job that calls a workflow; the parameter's bounds and its refusals hold; ci-gate blocks on cancelled and on timed_out for each limited job; revision 55 rebuilds from revision 56 by exact string swaps."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
---

# 220: CI jobs end by a time limit

## 1. Purpose

GitHub ends a job after 360 minutes when its workflow names no limit. In the CI workflow
this profile renders, only the AI review's job names one (spec 061). A job that hangs
keeps its pull request waiting for six hours, and on a self-hosted runner it keeps the
runner from every other job.

## 2. Territory

This spec establishes no file. The implementing change edits the profile's template, its
setup parameters and its revision table in `crates/statecraft-home/`, and declares its
`extends` edge there. Setting up this repository at revision 56 is a change of its own and
the owner's act.

## 3. Behavior

### 3.1 The code job

The job gets `timeout-minutes: 120`. The setup file gains the optional key
`ci.code.timeout_minutes`, a whole number from 5 to 360, which replaces it. The value is
recorded in the policy as `parameters.codeTimeoutMinutes`, and is absent when the key is.

The key beside an external `ci.code` refuses the plan, because a workflow of the project's
own then replaces the job, and GitHub takes no limit on a job that calls a workflow. The
project writes the limit in its own file.

### 3.2 The other jobs

`governance`, `preflight`, `supply-chain`, `workflow-lint`, `sg-scan`, `secret-scan`,
`review-exception` and `ci-gate` get `timeout-minutes: 20`, with no parameter.

`review-exception` waits for the owner's approval, which can take days. GitHub's documentation says that such
a job does not start before the approval, and that the limit is how long a job runs (read
2027-01-02). It does not say in words that the wait is left out. So the implementing change
first measures it: a job with a limit of one minute that waits longer for its approval has
to pass. If it does not, `review-exception` gets no limit.

The AI review's job keeps its own 20 minutes. A project's extra jobs, which call its own
workflows, get none (section 3.1). The setup's notes say so in one line, so that the
project sets a limit there itself.

### 3.3 What ci-gate reads

A job that the limit ended reaches `ci-gate` as `cancelled`. `ci-gate` blocks on it, as on
a failure, for each job that is required for the event, in a pull request, in the merge
queue and after a merge. It also blocks on `timed_out`, should GitHub ever report it so.
No rule that admits a skipped job admits either word.

`ci-gate` can itself end by its limit. The required check is then red or missing, and
GitHub merges nothing.

### 3.4 The revision and the upgrade

`github-actions-rust` revision 56 builds on revision 55. Beside the revision and its
identity, only the lines of sections 3.1 and 3.2 are added. The base's workflow judges the
change that adopts it.

## 4. Out of scope

- A hung process that stays on a self-hosted runner. The limit ends the job at GitHub.
  Whether a runner that no longer answers is freed has not been measured.
- Limits in a project's own workflows.
- Running such a job again by itself.

## 5. Resolved decisions

**2027-01-02 (drafting): 120 minutes, and 20.** Measured over the last 60 finished runs of
each of six projects on this profile: the slowest successful `code` job took 62 minutes in
one project and under 24 in every other, and no other job took more than 7. Cost: a hung
`code` job still holds a runner for two hours where a project does not set the key.

**2027-01-02 (drafting): `cancelled` is what the limit gives.** Two AI review jobs of this
repository ended `cancelled` after 20.2 minutes, which is that job's limit.

**2027-01-02 (implementation): `review-exception` names no limit yet.** Whether the wait for
its approval counts has to be measured with a real approval first (section 3.2), and an
approval is the owner's act. Cost: that one job can hold a runner for six hours if it hangs
after the approval.

**2027-01-02 (implementation): `review-exception` ends after 20 minutes too.** Measured with the
owner's approval: a job with a limit of one minute waited 5 hours and 37 minutes for it, then ran
and ended `success`. So the wait does not count, and section 3.2 asks for the limit. Revision 56
carries it, since no release holds that revision yet. This replaces the entry above. Cost: a
project that was set up from an unreleased build has the older text of revision 56.

**2027-01-02 (owner's decision of that date, as recommended): the code job's default is 120
minutes.** An honest run of 62 minutes has been measured, and a project that upgrades
without reading this must not lose one. Cost: a project with few runners sets a lower value
itself.

## 6. Open for the owner

Nothing.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows revision_fifty_six_
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_fifty_five_project_upgrades_to_revision_fifty_six
```
