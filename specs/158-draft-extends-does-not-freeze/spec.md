---
id: "158-draft-extends-does-not-freeze"
title: "Setup profile revision 45: a draft spec's extends edge does not freeze the approved code it extends, and a draft still cannot carry its own code"
status: approved
implementation: complete
created: "2026-12-12"
summary: >
  Amends spec 024 section 3.5. The ratification check refuses every changed
  path that any draft spec owns, and an additive extends edge makes a draft
  an owner, so a draft that declares its future edges freezes the approved
  crates it names: on 2026-12-12 three statecraft drafts froze four approved
  crates and failed an unrelated pull request, and the workaround moved the
  edges into YAML comments that nothing checks are restored. Revision 45
  refuses a path a draft owns by extends only when the same change also
  changes that draft's spec.md; a draft's establishes claim refuses as
  before. Three designs are compared in section 3.4.
amends:
  - "024-review-budget-and-ratification"
extends:
  # Section 2: the gate.sh template, the revision and its obligation line,
  # and the tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "024-review-budget-and-ratification"
obligations:
  - id: "R-1"
    kind: requirement
    text: "With governance.require_ratified true, a changed path a draft spec owns by establishes fails the coupling step, as revision 12 states."
    anchor: "3-1-the-rule"
  - id: "R-2"
    kind: requirement
    text: "A changed path a draft spec owns only by extends fails the coupling step when the same change also changes that draft's spec.md, and passes the ratification check otherwise; every other coupling rule applies to the path unchanged."
    anchor: "3-1-the-rule"
  - id: "R-3"
    kind: requirement
    text: "The check reads the edge of each owner record from spec-spine's index owner --json answer, from a typed edge member when the pinned spec-spine provides one and from the claim's trailing (establishes) or (extends) otherwise; an owner record whose edge it cannot read is treated as establishes."
    anchor: "3-2-reading-the-edge"
  - id: "V-1"
    kind: verification
    text: "Rendered revision 45: a change to a file in a crate a draft extends, coupled through the approved owner, passes; the same change with the draft's spec.md also changed fails; a change to a path a draft establishes fails; an owner record with no readable edge fails; revision 44 rebuilds from revision 45 by exact string swaps."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
---

# 158: A draft's extends edge does not freeze approved code

## 1. Purpose

Spec 024 section 3.5 (revision 12) makes ratification a merge condition. With
`governance.require_ratified` true, the coupling steps ask spec-spine which
specs own each changed path (`index owner`), and fail if any owner is
`draft`. An additive `extends` edge makes a spec an owner of the unit it
names, so a draft that declares the edges its build will need becomes an
owner of approved code before anyone has ratified it.

On 2026-12-12 the platform repository's drafts 017, 018 and 019 declared
`extends` over four approved crates. From then on every change to those
crates failed governance, and an unrelated two-line pull request (#164) was
blocked. The workaround (#170 to #172) removed the edges from the drafts and
kept them as YAML comments for the approving change to restore; the AI
review flagged, and the owner's delegate accepted as a residual, that
nothing checks the restoration. A second repository has the same rule and
nearly froze three crates the same way. This repository's convention that a
draft carries no `extends` on `main` is the same workaround.

The refusal exists for Constitution III, spec before code: code a draft
describes must not land before the draft is ratified. An `extends` edge
held by a draft does not, by itself, let any code land: the approved
owners of the unit still govern a change to it through coupling. The draft
becomes a route for its own code only when a change edits the draft's
`spec.md` together with the code, because the coupling step accepts an
authoring edit to any owning spec, the draft included.

## 2. Territory

This spec establishes no file. The implementing change edits the rendered
`gate.sh` template and its revision table in `crates/statecraft-home/`,
declaring its additive `extends` edge on that crate; a draft declares none.

## 3. Behavior

### 3.1 The rule

Revision 45 keeps revision 12's check, and changes one case. For each
changed path, and each draft spec among its owners:

| The draft owns the path by | The change also changes the draft's `spec.md` | Result |
|---|---|---|
| `establishes` (unit or floor) | either | fails, as revision 12 |
| `extends` only | yes | fails: the draft would be the route its own code lands by |
| `extends` only | no | passes this check; coupling to the approved owners still applies |

The failure message names the path, the draft and the edge. A pull request
that ratifies the draft (section 3.5's ratification) is unchanged: it needs
the owner exception, and at its head the spec is no longer `draft`.

### 3.2 Reading the edge

`index owner --json` gives each owner record a `claim` ending in
`(establishes)` or `(extends)`. The check reads a typed `edge` member when
the pinned spec-spine provides one, and the claim's suffix otherwise. A
record whose edge it cannot read either way is treated as `establishes`,
so a change in spec-spine's wording refuses rather than admits. The typed
member is a spec-spine request (section 6 item 2).

### 3.3 Upgrade behavior

As spec 024 section 3.7: a base whose `gate.sh` predates revision 45 runs
its own check, so the upgrade is not judged by the rule it adds. A
repository that adopts revision 45 may restore its drafts' `extends` edges
in an ordinary change after adoption.

### 3.4 The designs compared

| Design | What it does | Constitution III | spec-spine change |
|---|---|---|---|
| (a) this spec: a draft's `extends` does not refuse unless the change also edits the draft | Drafts carry their real edges; approved code stays changeable; a draft still cannot carry its own code | Kept: a draft's code needs either its own `spec.md` edit (refused) or an approved owner's coupling, which is ordinary approved work | None needed; a typed `edge` member is a robustness request |
| (b) spec-spine gains a declared-but-inactive edge state that approval activates | Edges are typed and visible while draft; the gate and coupling ignore inactive edges; approval turns them on, so restoration is checked by construction | Kept, and the edge set at approval is exactly what was reviewed | Yes: a new edge state in the schema, compile, index and coupling, then adoption here (D-06) |
| (c) status quo plus a check that an approving change restores commented edges | Drafts keep edges as comments; a new check compares the comment with the approving change's edges | Kept | None, but the check reads YAML comments, which no reader types, and a comment's form is free text |

Recommendation: (a), now. It needs no spec-spine release, it removes the
workaround in every repository that adopts revision 45, and the one way it
could let draft code in is closed by the second row of section 3.1. (b) is
the better long-term model and can follow; (a) does not prevent it. (c)
makes a free-text comment a governed input.

## 4. Out of scope

- The platform repository's and the other repository's adoption of
  revision 45; each is their own change.
- Restoring this repository's own drafts' edges; an ordinary change after
  adoption.

## 5. Resolved decisions

**2026-12-13 (owner's decision): design (a).** Former section 6 item 1.
The owner took the recommendation: a draft's `extends` edge refuses a
changed path only when the same change also changes that draft's
`spec.md`, and a draft's `establishes` refuses as before.

**2026-12-13 (owner's decision): ask spec-spine for a typed edge member.**
Former section 6 item 2. The owner took the recommendation: the request goes
to spec-spine, and revision 45 reads the claim's suffix until a
pinned spec-spine provides the member.

**2026-12-13 (owner's decision): design (b) is not taken now.** Former
section 6 item 3. The owner took the recommendation: it is revisited only if
the second row of section 3.1 refuses legitimate work.

**2026-12-16: what the check reads, and when it cannot.** The draft's
`spec.md` is the `specPath` that `registry list --json` gives the draft at
the candidate's tree, compared with the change's paths as the coupling step
lists them. A draft for which that answer names no path is refused, because
whether the change edits its `spec.md` cannot be read. A typed `edge` member
is read whenever it is present, before the claim, and a value other than
`establishes` or `extends` is an unreadable edge. Without one, a `floor`
record is `establishes`, as section 3.1's first row names it, and a unit
record is read from its claim. When one draft holds both edges on a path,
`establishes` decides. A path a draft owns only by `extends` with its
`spec.md` unchanged is named in the step's output with the draft, so a pass
on that row is visible.

## 6. Open for the owner

1. **Which design.** Closed by the owner on
   2026-12-13 (section 5). Recommendation: (a); consequence: drafts declare
   their edges again after adoption, approved code is never frozen by a
   draft, and a change that edits a draft's `spec.md` with code the draft
   extends is refused.
2. **The typed edge member.** Closed by the owner on
   2026-12-13 (section 5). Recommendation: ask spec-spine for an `edge`
   member (`establishes` or `extends`) on each `index owner --json` record;
   consequence: the gate stops reading prose. The request text is drafted,
   not filed. Revision 45 works without it by reading the claim's suffix
   and refusing what it cannot read.
3. **Design (b) later.** Closed by the owner on
   2026-12-13 (section 5). Recommendation: not now; revisit if (a)'s
   section 3.1 second row ever refuses legitimate work.

## Verification

Rendered revision 45 is run against fixture corpora: a draft `extends`
coupled through the approved owner passes; with the draft's `spec.md` also
changed it fails; a draft `establishes` fails; an unreadable edge fails;
revision 44 rebuilds from revision 45.

Each line is one command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows a_draft_extends_edge_does_not_freeze_the_code_it_extends
cargo test -p statecraft-home --locked --test setup_workflows a_draft_owner_refuses_and_a_ratification_needs_the_owner_exception
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_forty_four_project_upgrades_to_revision_forty_five
```
