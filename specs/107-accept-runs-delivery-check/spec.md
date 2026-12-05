---
id: "107-accept-runs-delivery-check"
title: "Acceptance also runs the repository's declared delivery check"
status: approved
implementation: complete
created: "2026-12-05"
summary: >
  Amends specs 005 and 082. accept ran only the Verification commands of the
  spec being built, so a candidate that broke the workspace's own test suite
  was accepted, delivered, and failed the repository's code job. A
  repository may now declare its delivery check in the committed project
  block, as one argument vector; accept runs it after the spec's own
  Verification passed, inside the same confinement, and a check that fails,
  times out or cannot be started means not accepted with its own reason. The
  acceptance record carries the check's outcome. Absent declares nothing and
  changes nothing.
amends:
  - "005-acceptance-and-evidence"
  - "082-judges-and-decision"
extends:
  # The declaration's reader, the check's outcome words and the receipt rule.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-acceptance/" }, nature: additive }
  # `accept` reads the declaration at the base and runs the check.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # The acceptance record's `deliveryCheck` member.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The project block keeps the `acceptance` member across a rewrite.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "082-judges-and-decision"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A repository declares its delivery check as project.acceptance.delivery_check in .statecraft/environment.json: one non-empty list of non-empty strings, an argument vector whose first word is a bare program name or an absolute path. accept reads it at the attempt's base revision, never from the candidate. A declaration file, project block, acceptance member or delivery_check member that is absent declares nothing, and accept then runs nothing beyond the spec's Verification commands, as before."
    anchor: "3-1-the-declaration"
  - id: "R-2"
    kind: requirement
    text: "When a check is declared and every Verification command of the spec passed, accept runs the check once, after them and before the candidate's head is read again, through the same execution path: the boundary is re-tested, the program is resolved only through the trusted PATH, and it runs with no shell in the prepared workspace with the same environment and the same 600-second deadline. Its exit code decides: zero is passed, any other is failed."
    anchor: "3-2-how-it-runs"
  - id: "R-3"
    kind: requirement
    text: "A check that failed, did not finish within the deadline, left a surviving process, could not be resolved or started, or whose declaration is malformed, means no receipt: the acceptance is failed with reason delivery-check-did-not-pass, which no other cause produces. A check that passed leaves the acceptance to the rules that already decide it."
    anchor: "3-3-what-it-decides"
  - id: "R-4"
    kind: requirement
    text: "The acceptance record of spec 082 section 3.5 carries deliveryCheck whenever a check was declared and the spec's Verification passed: command, the vector as declared; state, passed, failed or unknown; exitCode when the program ran to an exit; reason when the state is unknown. It is absent otherwise, and a record without it reads as no check run."
    anchor: "3-4-what-is-recorded"
  - id: "I-1"
    kind: invariant
    text: "A rewrite of the project declaration keeps the acceptance member byte for byte and never invents one; nothing reads the candidate's copy of the declaration to decide which check runs."
    anchor: "3-1-the-declaration"
  - id: "V-1"
    kind: verification
    text: "With no declaration accept is unchanged and records no deliveryCheck; a declared check that passes is accepted with deliveryCheck passed; one that fails is failed, delivery-check-did-not-pass, with exit code and review show naming that reason; a program that does not resolve and a malformed declaration are failed with state unknown; a failing Verification command runs no check; a candidate that removes the declaration still runs the base's check; the manifest keeps the member across a rewrite."
    anchor: "verification"
    inputs:
      - "crates/statecraft-acceptance/src/delivery.rs"
      - "crates/statecraft-acceptance/src/receipt.rs"
      - "crates/statecraft-cli/src/accept.rs"
      - "crates/statecraft-cli/src/decision.rs"
      - "crates/statecraft-run/src/review.rs"
      - "crates/statecraft-environment/src/manifest.rs"
---

# 107: Acceptance also runs the repository's declared delivery check

## 1. Purpose

Spec 005 section 3.2 runs the suite `spec-spine verify --plan` names for the
spec being built, and nothing else. In run `091-provider-qualify` the
builder added a verb and did not update the verb census test
`the_grown_command_tree_still_has_no_verb_that_publishes` in
`crates/statecraft-cli/tests/integration_slice.rs`. The spec's own
Verification commands did not run that test, so `accept` recorded the
candidate `accepted`, the policy landed it, and the pull request failed the
repository's `code` job. The defect is that acceptance never asks the
question the repository's own delivery gate asks.

No existing declaration states that question. `landing.pre_push` (spec 063
section 3.1) is meant for the seconds-long governance checks and is run
outside the confinement, which is why spec 082 section 3.9 declines it for
candidate content; `project.commands` is the agent's command allowance; the
setup profile's parameters are rendered into CI and read by nothing at run
time. So this spec adds the smallest one (section 5).

## 2. Territory

No file is claimed. The declaration's reader, the check's outcome and the
receipt rule are `crates/statecraft-acceptance/` (spec 005's). `accept`, in
`crates/statecraft-cli/` (spec 006's), reads the declaration at the base and
runs the check. The acceptance record is `crates/statecraft-run/` (spec
003's) and the project block that carries the member is
`crates/statecraft-environment/` (spec 002's).

## 3. Behavior

### 3.1 The declaration

The committed project block gains one member:

```json
"project": { "acceptance": { "delivery_check": ["make", "code"] } }
```

| Member | Value | Absent |
|---|---|---|
| `acceptance.delivery_check` | One argument vector: a non-empty list of non-empty strings. The first word is a bare program name or an absolute path. | Nothing runs beyond the spec's Verification commands. |

It is an argument vector, never a shell string: `accept` runs it with no
shell, so a word holding a space or a `;` is one argument. A repository that
wants a shell says so in the vector, `["sh", "-c", "..."]`.

`accept` reads the member from `.statecraft/environment.json` **at the
attempt's base revision**, through the trusted Git of spec 005 section 3.19
rule 2, as spec 082 section 3.7 reads `review`. A candidate that removes,
narrows or replaces its check is judged by the base's check, and the
environment manifest is already an authority-set path (spec 005 section
3.3), so the candidate's change to it is held as before.

Each of these is a **malformed** declaration: a file that does not parse, a
`project` or `acceptance` that is not an object, a `delivery_check` that is
not a list, is empty, or holds an entry that is not a string or is empty.
Only the committed project layer supplies the member. The manifest carries it
opaquely, as it carries `review` and `landing`, so a rewrite of the
declaration keeps it exactly and an absent member stays absent.

### 3.2 How it runs

The check runs only when every Verification command of the spec passed
(spec 005 section 3.2): a suite that failed or did not run is already not
accepted, and running the slower check after it adds no answer. It runs
once, after the last Verification command and before the candidate's head
is compared again (spec 005 section 3.19 rule 2), so a check that moves the
head is caught exactly as a Verification command that moves it is.

It runs through the path the Verification commands use. The boundary is
re-tested before it as before each of them. Its first word is resolved
through the boundary's trusted PATH entries only, so a relative path and a
program inside the workspace do not resolve. It runs in the prepared
workspace, with the environment the boundary admitted and the per-attempt
cache root of spec 005 section 3.19 rule 1, under the same 600-second
deadline, and with no input. A boundary that fails its re-test is the
refusal of section 3.19 rule 3, as it is for a Verification command.

The exit code decides. Unlike a Verification command, no structured report
is read: the check is the repository's own gate, and its exit status is the
answer that gate gives its own CI.

### 3.3 What it decides

| What happened | `state` | Acceptance |
|---|---|---|
| The program exited 0 | `passed` | decided by the rules that already decide it |
| The program exited non-zero | `failed` | `failed`, `delivery-check-did-not-pass` |
| The deadline passed, or a process survived it | `unknown` | `failed`, `delivery-check-did-not-pass` |
| The program did not resolve or could not be started | `unknown` | `failed`, `delivery-check-did-not-pass` |
| The declaration is malformed or cannot be read at the base | `unknown` | `failed`, `delivery-check-did-not-pass` |

The new reason is a `NoReceipt` reason beside `suite-did-not-pass`, checked
after it in `mint`: the spec's Verification failing reads
`suite-did-not-pass`, the delivery check failing reads
`delivery-check-did-not-pass`, and no other cause produces the second. An
authority change, a moved head and a dirty work tree are checked first, as
before. A malformed declaration fails closed: it is never read as no check.
The `accept` exit code is 1, a finding, as for every `failed` acceptance.

### 3.4 What is recorded

The acceptance record of spec 082 section 3.5 gains `deliveryCheck`:

| Member | Holds |
|---|---|
| `command` | The vector as declared; empty when the declaration was malformed. |
| `state` | `passed`, `failed` or `unknown`, the words of spec 005 section 3.2. |
| `exitCode` | The exit code, when the program ran to an exit. |
| `reason` | Why the check did not run to an answer, when `state` is `unknown`. |

It is present whenever a check was declared and the spec's Verification
passed, whatever the acceptance word, and absent otherwise. A record written
before this spec has none and reads as no check run. The record's `reason`
is the acceptance's reason word, so `review show`, which returns the record,
tells `suite-did-not-pass` from `delivery-check-did-not-pass`, and its
`next` is `operator`, `not-accepted`, for both, as before; the loop of spec
083 stops on that answer and the record says which. The `failed` answer of
`accept` carries the same object under its reason.

### 3.5 The amended specs

Spec 005 section 3.2's suite gains the check of section 3.2 and section
3.4's receipt is minted only when it did not fail; the receipt's own members
are unchanged. Spec 082 section 3.5's acceptance record gains the member of
section 3.4. No acceptance command of either spec is replaced, so this spec
declares no `amends_verification`.

## 4. Out of scope

- A deadline of the repository's choosing. The check shares the
  Verification commands' 600 seconds; a check that needs longer is
  `unknown` and not accepted, which is the safe reading.
- Naming the check in the receipt. The receipt's format is shared with the
  platform (spec 005 section 3.11); the record carries the outcome.
- Declaring a check for this repository. That is a change to the
  environment manifest, an authority change of its own (section 5).
- `landing.pre_push`, which keeps its meaning and its place.
- A structured report from the check, and capturing its output in the record.

## 5. Resolved decisions

**2026-12-05: a new `acceptance` member, not a `review` or `landing` key.**
`review` is validated member by member by spec 082 section 3.7, which
refuses a member it does not read, and its digest is recorded with each
decision; a new key there would change both. `landing` belongs to the land
verbs and runs outside the confinement. The check is acceptance's question,
so it sits in a member of its own, named for the verb that reads it, in the
project block's snake-case spelling.

**2026-12-05: this repository declares nothing yet.** Its delivery check
would be `make code`. In a candidate workspace under
`.statecraft/state/workspaces/<run>` no `.cargo/config.toml` above the
workspace sets a target directory, and `CARGO_HOME` points into the empty
per-attempt cache root, so Cargo builds the whole workspace into a new
`target/` inside the workspace on every attempt and needs the registry
reachable from inside the confinement. Whether a cold build with its tests
and clippy fits in 600 seconds there is not measured. Declaring it is an
authority change and waits for that measurement.

**2026-12-05: implementation.** `statecraft_acceptance::delivery::declared`
reads the member and names each malformation. The outcome type,
`DeliveryCheck`, lives with the acceptance record in `statecraft-run`,
which the acceptance crate already depends on, and `SuiteResult` carries it
beside the checks. `mint` refuses `DeliveryCheckDidNotPass` after
`SuiteDidNotPass`. `accept` reads the declaration at the base with the
trusted Git, runs the check through `capture_confined` under the boundary
the suite admitted, and copies the outcome into the record. The project
block of `statecraft-environment` carries `acceptance` opaquely, as it
carries `landing`.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-acceptance --locked --lib delivery_check_
cargo test -p statecraft-environment --locked --lib delivery_check_
cargo test -p statecraft-cli --locked --test review_decision delivery_check_
```
