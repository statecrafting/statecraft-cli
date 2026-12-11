---
id: "144-governance-extra-checks"
title: "Setup profile revision 43: governance.extra_checks runs a closed set of read-only spec-spine checks in the managed governance job"
status: approved
implementation: in-progress
created: "2026-12-10"
summary: >
  Amends spec 002. The managed governance job runs spec-spine check, lint,
  index coverage and index check, and nothing else of spec-spine. rustev
  also needs reference check, which check does not cover, so it runs it from
  a hand-owned required workflow with its own spec-spine install. Revision
  43 adds governance.extra_checks: at most eight entries, each one verb from
  a closed list of read-only spec-spine checks with its arguments in a
  closed form, run by the rendered gate after the existing checks with the
  pinned spec-spine and under the family exit contract. The list holds one
  verb today, reference check with one request file. No entry can carry a
  shell word, a flag or a path outside the repository. The list is read
  from the policy at the base, so changing it is an authority change.
amends:
  - "002-environment-lifecycle"
extends:
  # The gate and CI workflow templates, the parameter and its validation,
  # the revision and its obligation line, and the tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "010-profile-unresolved-claims"
  - "023-contained-commit-walk"
  - "044-supply-chain-profile"
obligations:
  - id: "R-1"
    kind: requirement
    text: "governance.extra_checks is a list of one to eight objects, each exactly {\"verb\":\"reference check\",\"request\":<path>} while the closed list holds only that verb; the path is a plain repository-relative path of letters, digits, '.', '_', '-' and '/', not absolute, not beginning with '-', holding no '..' segment, and naming a regular file git tracks at the target; a repeated entry, an unknown verb, an extra key or any other value refuses the plan; a project that runs none omits the parameter."
    anchor: "3-1-the-parameter"
  - id: "R-2"
    kind: requirement
    text: "The plan refuses an entry whose verb the selected spec-spine does not list in its capabilities document, naming the verb and the pinned release."
    anchor: "3-1-the-parameter"
  - id: "R-3"
    kind: requirement
    text: "The governance job runs, after its existing checks and on every event, gate.sh extra, which reads the entries from the policy at the base, validates each again by R-1's shape, and runs each in order as the pinned spec-spine with exactly the argument vector of section 3.2, never through a shell; each result is translated by the gate's family table, every entry runs whatever an earlier one returned, and the step then exits with the highest translated code among them, so any nonzero result fails the job, and the job summary names each entry and its result."
    anchor: "3-2-what-the-gate-runs"
  - id: "R-4"
    kind: requirement
    text: "The entries are rendered into the policy as parameters.extraChecks; a pull request that adds, removes or changes one is an authority change judged by the base; the commit walk of spec 023 does not run them."
    anchor: "3-3-authority-and-scope"
  - id: "R-5"
    kind: requirement
    text: "Every plan carries a revision 43 line among its obligations; a revision 42 project that does not set the parameter upgrades in one ordinary plan in which gate.sh and the CI workflow are the only templates that change beyond the revision and identity they name, and with none declared the step reports that none is declared and exits 0; no required remote check and no branch-protection authority changes."
    anchor: "3-4-the-revision-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "Each malformed entry (unknown verb, extra key, flag-like or traversing or absolute path, shell metacharacter, untracked or absent request, nine entries, a repeat) refuses the plan; a pin whose capabilities lack the verb refuses; the rendered gate, with a stub spec-spine recording its argv, runs each base entry in order with exactly the closed vector, maps exit 1, 2, 3 and 4 to 1, 2, 4 and 4, runs every entry before failing, ignores entries the candidate's policy adds, and with none declared exits 0; a revision 42 project upgrades."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/gate.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
---

# 144: Setup profile revision 43: governance.extra_checks

## 1. Purpose

`gate.sh governance` runs `spec-spine check --fail-on-warn`, `lint
--fail-on-warn`, `index coverage` and `index check` (spec 010 decides the
last two flags), and the authored-content script. A project whose corpus
also commits generated reference pages has no managed way to judge them:
`check` does not read reference pages.

Issue #681 (from #437 item 2): rustev runs `spec-spine reference check`
from a hand-owned required workflow, `boundaries.yml`, which installs
spec-spine a second time with its own steps. That workflow sits outside the
profile's pin, its base-read gate and its exit contract.

This revision lets a project name read-only spec-spine checks the managed
governance job runs. The parameter must not become a way to run a command
of the candidate's choosing in a job that holds the gate's trust, so both
the verbs and their arguments are closed.

## 2. Territory

This spec establishes no file. It changes the `gate.sh` and
`statecraft-ci.yml` templates under
`crates/statecraft-home/profiles/github-actions-rust/`, the revision, its
obligation line, the parameter and its validation in
`crates/statecraft-home/src/setup.rs` and `setup_input.rs`, and the tests
under `crates/statecraft-home/tests/`. The implementing change declares its
additive `extends` edge on `crates/statecraft-home/`; a draft declares none.

## 3. Behavior

### 3.1 The parameter

`governance.extra_checks` is a list of one to eight entries. The verbs an
entry may name are a closed list the profile carries, and each verb fixes
its entry's keys:

| `verb` | Keys | Runs |
|---|---|---|
| `reference check` | `request`: the export request document | `spec-spine reference check --request <request>` |

```json
"governance.extra_checks": [
  { "verb": "reference check", "request": "docs/reference/export-request.json" }
]
```

A verb joins the list only by a profile revision whose spec shows it reads
and never writes: it judges the committed tree, and its exit is in the
family contract. `reference check` "regenerate[s] in memory and compare[s]
with the committed pages; never writes".

A path value is plain and repository-relative: only letters, digits, `.`,
`_`, `-` and `/`; not absolute; not beginning with `-`; no `..` segment; no
empty segment; and it names a regular file git tracks at the target, which
is a prerequisite observed as `deny.toml` is (spec 044). Any other verb, an
extra or missing key, a value of another type, a repeated entry, an empty
list or a ninth entry refuses the plan with the key and the reason; a
project that runs none omits the parameter.

The plan also asks the selected spec-spine for its `capabilities` document
(spec-spine's spec 170) and refuses an entry whose verb it does not list,
naming the verb and the pinned release: a pin too old for the verb fails at
plan time and not in CI.

### 3.2 What the gate runs

The governance job gains one step after `gate.sh governance`, on every
event the job runs on:

```yaml
      - name: Extra governance checks
        run: sh "${STATECRAFT_GATE:?}" extra
```

`gate.sh extra` reads `parameters.extraChecks` from the policy at the base,
as every rule is read, and never from the candidate. It applies section
3.1's shape again to each entry. An entry that does not pass is not run and
fails the step with exit 2, naming it. Each passing entry runs as the pinned
spec-spine with exactly this argument vector, built word by word and never
passed through a shell or `eval`:

```text
<pinned spec-spine> reference check --request <request>
```

Each result goes through the gate's existing family table (the
`spec_spine` function): 0 ok, 1 a finding, 2 refused, 3 read as 4 because
the gate's own fixed invocation was refused as usage, 4 failed. Every entry
runs whatever an earlier one returned, and the step then exits with the
highest code among them. The job summary gets one line per entry: its verb,
its request and its result word.

With no entries the step prints `no extra governance check is declared
(governance.extra_checks)` and exits 0.

### 3.3 Authority and scope

The entries are rendered into the policy as `parameters.extraChecks`. The
policy is in the authority set, so a pull request that adds, removes or
changes an entry is an authority change, and because `gate.sh extra` reads
the base, the candidate's list judges nothing until it lands.

The request file an entry names is the project's own content. This spec
does not add it to the authority set, as the owner decided (section 5,
2026-12-10): it is judged by the check it configures, and by the review.

The commit walk of spec 023 runs `gate.sh governance` at each commit; it
does not run `gate.sh extra`. An older commit's pin may predate a verb, and
the check judges the head, which is what lands.

### 3.4 The revision and the upgrade

The profile becomes revision 43 with a new identity, and every plan carries
an obligation line for it. A revision 42 project that does not set the
parameter upgrades in one ordinary plan in which `gate.sh` and the CI
workflow are the only templates that change; a second plan writes nothing.
No required remote check and no branch-protection authority changes: the
step is inside `governance`, which `ci-gate` already needs, so it cannot be
skipped into a green gate.

## 4. Out of scope

- Makefile targets or arbitrary commands, which issue #437 item 2 also
  offered; the closed list exists to exclude them.
- Verbs that need inputs from outside the repository, such as
  `interface verify` (local checkouts of other corpora) or
  `documentation manifest freshness` (context packets).
- Running a check locally under `make gate`, which is the project's.

## 5. Resolved decisions

**2026-12-10 (owner's decision): `governance.extra_checks`.** A list, at
most eight, of read-only spec-spine verbs the managed governance job runs
after `check`, each under the family exit contract; the allowed shape is
strict, verbs from a closed list of read-only spec-spine subcommands with
no shell and no arguments beyond a closed form, so the parameter cannot run
arbitrary commands; it is rendered into the policy, so changing it is an
authority change. The owner confirmed the recommendation in session on
2026-12-10 (issue #681).

**2026-12-10: one verb to start.** `reference check` is the one an adopter
needs. Each further verb brings its own argument form, and each form is a
surface to validate, so it joins with a revision of its own.

**2026-12-10: every entry runs.** Stopping at the first failure would hide
a second finding until the first is fixed; the step reports all and fails
with the worst.

**2026-12-10 (owner's decision): the request file is not in the authority
set.** Former section 6 item 1. The owner took the recommendation, as section
3.3 has it: the file configures what `reference check` compares, a change to
it changes the generated pages it is checked against in the same pull
request, and putting it in the authority set would make every reference
export change cost an owner exception.

**2026-12-11: choices of the implementation.** The design was silent on
each; none changes a requirement.

- *The capabilities document asked (section 3.1, R-2).* The plan asks the
  spec-spine core it links (`spec_spine_core::capability_catalog`) and reads
  a verb as the words of an operation's command line. The plan already
  requires an exact pin to name the linked producer's release, so the
  selected spec-spine and the linked core are one release and their catalog
  is one document; no binary is run to plan. `Bound.spine_verbs` lets a
  caller that did read another document bind it, and is how the refusal is
  tested. The refusal names the verb and `Bound.producer_version`.
- *An untracked or absent request (section 3.1, V-1).* It is a prerequisite
  observed as `deny.toml` is, as section 3.1 says, so the plan is withheld
  and writes nothing, naming the path; it is not an error of the parameter's
  value. A malformed value is.
- *The step (section 3.2).* It carries the `BASE_SHA` environment of the
  `Governance` step before it, which is how `gate.sh` learns the base. Its
  `run` first asks whether the base's `gate.sh` has the `extra` verb and,
  when it has not, says so and passes, as `preflight` does (revision 18):
  on the pull request that adopts revision 43 the gate is the base's,
  revision 42's, and its usage error would fail the adoption. Such a base
  carries no policy that could declare a check.
- *What `gate.sh extra` reads with no base.* A local run names no base and
  reads the working tree's policy, as every mode does. A base that carries
  no policy (the adoption) declares none. A base that is named and cannot
  be read refuses (2).
- *The second judgement (section 3.2).* Besides the shape, the gate refuses
  (2) and does not run: a list over eight or not a list, where nothing
  runs; a repeated entry; and a request that is not a regular file git
  tracks in the tree being judged. A refused entry gets a summary line too,
  with the words `not run, refused`.
- *The result words.* `ok`, `finding`, `refused`, `failed`, by the
  translated code. The lines go to the log and, when `GITHUB_STEP_SUMMARY`
  is set, to the job summary.

## 6. Open for the owner

1. **The request file and the authority set.** Closed by the owner on
   2026-12-10 (section 5): the request file is left out of the authority set.
   Kept as a numbered entry so later references stay stable.

## Verification

Each line is one command; the tests are written by the implementation. The
gate tests run the rendered `gate.sh` with a stub spec-spine on `PATH` that
records its argument vector.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows governance_extra_checks_
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_two_project_upgrades_to_revision_forty_three
```
