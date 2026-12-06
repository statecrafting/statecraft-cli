---
id: "112-adopted-authored-inputs"
title: "An adopted authored input the project has edited is customized, information and not a doctor finding"
status: approved
implementation: complete
created: "2026-12-06"
summary: >
  Amends spec 002 section 3.5. An adopted file is one the product depends on
  and does not own, recorded with the digest observed at adoption. Spec 002
  reports any digest difference on an adopted entry as drifted, a finding, so
  an owner's own edit to an adopted spec-spine.toml (every pin move specs 018
  and 033 expect of them) makes doctor exit non-zero for good. An adopted
  entry whose path is on the closed authored-input list now reads customized
  when its bytes differ: information, both digests named, exit unchanged,
  nothing repaired. Every other digest difference, managed or adopted, is
  still drifted, and missing, foreign and shadowed are still findings.
amends:
  - "002-environment-lifecycle"
extends:
  # The rule: `doctor`'s per-entry state in the library spec 002 owns.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: corrective }
  # The one caller supplies the closed list it already holds, and the
  # binary-level test.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
depends_on:
  - "002-environment-lifecycle"
  - "006-command-surface"
  - "009-governance-producer"
  - "018-governed-bootstrap-inputs"
  - "033-consented-spine-pin"
obligations:
  - id: "R-1"
    kind: requirement
    text: "For a manifest entry of class adopted whose path is on the closed authored-input list (spec-spine.toml, the 000-bootstrap spec, the constitution and the contract), present on disk with a digest other than the recorded one, doctor reports the state customized, naming the digest recorded at adoption and the digest found; the state is not a finding, does not change the exit code, and doctor rewrites neither the file nor the manifest."
    anchor: "3-1-the-rule"
  - id: "R-2"
    kind: requirement
    text: "When any entry is reported customized under R-1, doctor carries one note, information that never changes the exit code, saying that adopted authored inputs are compared with the digest observed at adoption for information only and that the control for authored text is spec-spine's check, the coupling gate and review."
    anchor: "3-1-the-rule"
  - id: "I-1"
    kind: invariant
    text: "A managed entry with the reference role whose digest differs is drifted and a finding, exit 1, whatever its path, including a path on the closed list; a managed authored input keeps seeded and customized as spec 002 section 5 has them."
    anchor: "3-2-what-does-not-change"
  - id: "I-2"
    kind: invariant
    text: "An adopted entry off the closed list whose digest differs is drifted and a finding; an adopted authored input absent on disk is missing and a finding; one whose digest matches is present, foreign or shadowed exactly as before."
    anchor: "3-2-what-does-not-change"
  - id: "I-3"
    kind: invariant
    text: "No other verb changes what it does with an adopted entry: env plan, env apply and env upgrade withhold it whatever its bytes, env remove leaves it, init plan reports it adopted and never rewritten, transfer is unchanged, and the digest recorded at adoption is never rewritten."
    anchor: "3-2-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Library tests: an edited adopted configuration and constitution are customized with both digests, exit 0, one note, no byte written; a managed reference edited at a listed path and off it is drifted, exit 1; an adopted template or script edited is drifted, an adopted authored input deleted is missing, exit 1; with no list supplied the edited adopted configuration is drifted; env plan withholds the edited adopted path as adopted and env remove leaves it. A binary test on a declaration shaped like this repository's shows the same states through doctor's JSON and human answers."
    anchor: "verification"
    inputs:
      - "crates/statecraft-environment/src/doctor.rs"
      - "crates/statecraft-environment/tests/adopted_authored_inputs.rs"
      - "crates/statecraft-cli/src/main.rs"
      - "crates/statecraft-cli/tests/provenance.rs"
---

# 112: An edited adopted authored input is customized, not drifted

## 1. Purpose

Spec 002 section 3.2 defines an **adopted** path: "it existed before, and the
product depends on it but does not own it. Recorded in the manifest as
adopted, with the digest observed at adoption. Never rewritten." Its section
3.5 then reports every manifest entry whose digest differs as `drifted`, and
section 3.10 makes `doctor` exit non-zero on any `drifted`.

Together those make the owner's own edit to a file the product does not own a
permanent `doctor` failure. This repository meets it: `spec-spine.toml` was
adopted on 2026-09-25 and has been edited since at every spec-spine pin move
and index change, so `doctor .` reports `drifted spec-spine.toml (expected
e3ecfc29..., found a6bd1601...)` and exits 1 with nothing to repair. The only
cure spec 002 offers is releasing the path to `user` and adopting it again
after every edit (section 3.35), which records an act nobody performed.

The edits are expected by the corpus itself. Spec 018 section 3.4 names the
target owner as the owner of an existing adopted file's exact pin and has
initialization inspect it, never rewrite it; spec 033 moves that adopted pin
by a consented value edit and leaves the recorded digest as it was. Spec 002
section 5 (2026-09-24, provenance) already holds the answer for the same files
when this product seeded them: an edited authored input is `customized`,
information, because "the digest comparison is not the control for authored
text". It left the adopted copies of those files at `drifted`. This spec
closes that gap and no other.

## 2. Territory

No file is claimed. The rule lives in `doctor` in
`crates/statecraft-environment/` (spec 002's). The closed authored-input list
is spelled by the governance layout in `crates/statecraft-home/` (spec 002's),
`producer::is_authored_input`, unchanged; the one production caller of
`doctor`, in `crates/statecraft-cli/` (spec 006's), passes it.

## 3. Behavior

### 3.1 The rule

Per manifest entry, before section 3.5's `drifted` row applies:

| Entry | On disk | State | Finding |
|---|---|---|---|
| `adopted`, path on the closed authored-input list | digest differs from the recorded one | `customized` | no |

The closed list is spec 002 section 5's (2026-09-24, provenance item 1):
`spec-spine.toml`, `<specs_dir>/000-bootstrap/spec.md`,
`<standards_dir>/constitution.md` and `<standards_dir>/contract.md`, as the
governance layout spells them. It is read by path, never inferred from bytes,
and this spec adds no path to it.

The human answer names both digests, labelled for what they are:
`customized <path> (adopted <recorded>, found <on disk>)`. The JSON answer
carries the state word `customized`, the word an edited managed authored input
already reads, so a reader of the entry list meets no new word. When any entry
reads `customized` under this rule, `doctor` adds one note: adopted authored
inputs are compared with the digest observed at adoption for information
only; the product does not own them, and the control for authored text is
spec-spine's `check`, the coupling gate and review.

`doctor` stays read-only. Nothing here rewrites the file, refreshes the
recorded digest, or moves the path between classes.

### 3.2 What does not change

| Case | Behavior |
|---|---|
| A managed entry, role `reference`, digest differs (a template, `.statecraft/AGENTS.md`, a rendered workflow, an adapter file) | `drifted`, a finding, exit 1. |
| A managed `reference` entry at a path on the closed list (recorded before provenance) | `drifted`, a finding, exit 1: it is managed, and the product would rewrite it. |
| A managed authored input | `seeded` or `customized`, as spec 002 section 5 has them. |
| An adopted entry off the closed list, digest differs (an adopted template, a path an operator adopted through section 3.35) | `drifted`, a finding, exit 1. |
| An adopted authored input absent on disk | `missing`, a finding, exit 1. |
| An adopted entry whose digest matches | `present`, `foreign` or `shadowed`, as before. |
| `env plan`, `env apply`, `env upgrade` naming an adopted path | Withheld, reason adopted, whatever its bytes. |
| `env remove` | Adopted paths are never touched. |
| `init plan`, `init apply` | `withhold <path>: adopted, never rewritten`, as before. |
| `transfer plan`, `apply`, `revert` | Unchanged; rule 6 still refuses a revert after an unrecorded edit. |
| A caller of the library that supplies no list | Every adopted entry reads as before this spec. |

**Security.** The rule can only turn a `drifted` adopted entry on the closed
list into information. A managed file, the product's own and the one an
upgrade would rewrite, is never `customized` by this rule, so a changed
managed file never reads as fine. An authored input that is edited is
governed where authored text is governed, as spec 002 section 5 already says
for the seeded copies of the same four files.

### 3.3 The amended spec

Spec 002 section 3.5: the `drifted` row ("On disk, digest differs") does not
cover an adopted entry on the closed authored-input list, which reads
`customized` as section 3.1 above says. Section 3.10's row "exits non-zero on
any `drifted`, `missing`, `foreign` or `unmanaged-write`" stands as written.
No acceptance command of spec 002 is replaced.

## 4. Out of scope

- Widening the rule to every adopted entry, or adding a path to the closed
  list.
- Refreshing the digest recorded at adoption, by `doctor`, `init` or the pin
  move of spec 033.
- A `seeded` word for an adopted entry whose digest matches: it stays
  `present`, because the product never seeded it.

## 5. Resolved decisions

**2026-12-06: an amendment, not a code fix.** Spec 002 section 3.5 gives one
`drifted` row for every entry, section 3.10 makes it a non-zero exit, and the
2026-09-24 provenance entry carved out only `managed` entries with the
authored-input role, stating that an existing file "is adopted, as today".
The code did what the spec required, so the requirement is what changes.

**2026-12-06: the closed list, not every adopted entry.** Section 3.2 says the
product does not own any adopted file, which would support a wider rule. The
corpus says editing is expected only of the four authored inputs (spec 002
section 5, spec 009 section 3.15's "authored standards or specs are not
disposable templates", spec 018 section 3.4's owner of the adopted pin). An
adopted template, or a path an operator adopted by name, carries no such
statement, and its recorded digest may be what the operator wanted watched.
The narrow rule cures the defect and leaves those readings as they were.

**2026-12-06: the word `customized`.** Spec 002 already uses it for an edited
managed authored input and, in section 3.13, for a root `AGENTS.md` the user
has edited: a file the user authors that differs from what the product
recorded, reported and left alone. A new word would ask every reader of the
JSON entry list to learn one for the same meaning. The human answer keeps the
two cases apart by labelling the recorded digest `adopted`, not `seed`,
because this product never seeded an adopted file.

**2026-12-06: the caller supplies the list.** The list is spelled by the
governance layout, which `statecraft-home` owns and `statecraft-environment`
cannot see, so `doctor` takes it as a parameter, as spec 002 section 5
(2026-09-20) has explicit inputs rather than inferred ones. A caller that
answers `false` for every path gets the behavior before this spec, so the
default fails toward a finding.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-environment --locked --test adopted_authored_inputs
cargo test -p statecraft-environment --locked --test authored_inputs
cargo test -p statecraft-environment --locked --test negative_cases
cargo test -p statecraft-cli --locked --test provenance adopted_authored_inputs_
```
