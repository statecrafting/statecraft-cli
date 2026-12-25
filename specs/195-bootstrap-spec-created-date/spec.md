---
id: "195-bootstrap-spec-created-date"
title: "init writes the day it ran as the created date of the bootstrap spec it writes"
status: approved
implementation: in-progress
created: "2026-12-25"
summary: >
  Amends spec 011. The governance producer returns the bootstrap spec with the
  text REPLACE-WITH-DATE as its created date, because the library reads no
  clock, and init writes that text into the project. spec-spine will warn about
  a created value that is no date, so a project set up by init would fail its
  own gate. This spec has init put the day of the run there.
amends:
  - "011-init-bootstrap-spec"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "011-init-bootstrap-spec"
obligations:
  - id: "R-1"
    kind: requirement
    text: "When init writes the bootstrap spec, a frontmatter created value that is exactly the producer's placeholder REPLACE-WITH-DATE becomes the UTC day of that run's clock as YYYY-MM-DD; any other value, and every other byte beyond spec 011's own change, stays as the producer returned it."
    anchor: "3-behavior"
  - id: "R-2"
    kind: requirement
    text: "A bootstrap spec that already exists keeps its created value, whatever it holds."
    anchor: "3-behavior"
  - id: "V-1"
    kind: verification
    text: "init apply in an empty project writes the clock's day; an apply on a later day changes no byte of that file; a producer whose created value is not the placeholder is written unchanged; and the linked producer still returns the placeholder."
    anchor: "3-behavior"
    inputs:
      - "specs/011-init-bootstrap-spec/spec.md"
---

# 195: The bootstrap spec's created date

## 1. Purpose

`init` writes `<specs_dir>/000-bootstrap/spec.md` from the governance
producer's bytes. They hold `created: "REPLACE-WITH-DATE"`: the library reads no
clock, so its caller has to fill the date, and nothing here does. spec-spine
plans a lint warning for a `created` that is not a date, and a gate that fails
on warnings would then refuse every project `init` had just set up.

## 2. Territory

`crates/statecraft-home/`, where `init` prepares the file, through an `extends`
edge. No unit is claimed.

## 3. Behavior

Spec 011 section 3.2 allows one change to the producer's bytes. This spec adds a
second:

1. In the frontmatter, a `created` whose value is exactly the producer's
   placeholder becomes the UTC day of the run's own clock, in quotes, as
   `YYYY-MM-DD`. A line outside the frontmatter is untouched.
2. Any other value is the producer's and stays.
3. The recorded digest is of the bytes written, as spec 011 has it.
4. A file already there is adopted and never rewritten (spec 011), so a project
   set up earlier keeps the placeholder until a person replaces it.
5. A setup plan's identity binds the producer's own bytes, placeholder included,
   so the date changes none. The identity of an `init` plan that binds the bytes
   it will write changes with the day: one approved before midnight UTC and
   applied after it is refused as changed, and is planned again.

## 4. Out of scope

- Filling the date of any other spec, or of an existing one.
- The lint, which is spec-spine's and follows a release that carries this.

## 5. Resolved decisions

**2026-12-25 (owner's decision, "go with all your recommendations").** The
decision was on spec-spine's list, and names the order: the lint comes after
this product fills the date at `init`.

**2026-12-25: UTC.** Every other time this product records is UTC, and the local
zone would make the same plan differ between two machines.

## Verification

```verify:cli
cargo test -p statecraft-home --locked --lib producer::tests::with_created_replaces_only_the_placeholder_in_the_frontmatter
cargo test -p statecraft-home --locked --test bootstrap_spec
```
