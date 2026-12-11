---
id: "143-plan-keeps-declared-revision"
title: "init plan keeps the profile revision the repository declares, and env upgrade is the explicit step to the newest"
status: approved
implementation: in-progress
created: "2026-12-10"
summary: >
  Amends specs 002, 006 and 018. init plan renders the one revision the
  binary registers, so on a repository that declares an older revision any
  parameter change is also a profile upgrade: on rustev, at revision 27,
  changing one parameter planned revision 28 and rewrote 12 managed files.
  init plan now keeps the revision the repository declares. It renders that
  revision when this binary can, which it establishes by reproducing the
  recorded profile identity, and otherwise refuses, naming env upgrade and
  the two revisions. env upgrade gains the setup profile: it plans the move
  to the newest revision this binary renders, under a plan identity, and
  applies only that reviewed plan. A parameter change never moves the
  revision.
amends:
  - "002-environment-lifecycle"
  - "006-command-surface"
  - "018-governed-bootstrap-inputs"
depends_on:
  - "002-environment-lifecycle"
  - "006-command-surface"
  - "018-governed-bootstrap-inputs"
  - "033-consented-spine-pin"
  - "086-declared-runner"
extends:
  # The closed list of renderable revisions, the declared-revision rule and
  # its three refusals, and the flow's upgrade request and its identity.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # `env upgrade` gains the setup profile: `--plan <identity>`, the profile
  # half of the answer, and the order of the two halves.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "When the manifest records a setup selection, init plan and init apply render exactly its recorded revision, with the effective parameters of spec 018; a supplied input, a declared parameter or a --spine request never changes the revision; with no recorded selection they render the newest revision this binary renders."
    anchor: "3-1-the-declared-revision-is-kept"
  - id: "R-2"
    kind: requirement
    text: "A revision is renderable by this binary when the binary holds every template and every revision-dependent rule for it and the profile identity it computes for that revision equals the identity the manifest records; the binary states its renderable revisions as a closed list, which always holds the newest."
    anchor: "3-2-what-can-render-means"
  - id: "R-3"
    kind: requirement
    text: "When the recorded revision is not renderable, init plan refuses with exit 2 before any write and says which case holds: newer than this binary renders (upgrade statecraft-cli), or older and not retained, or the recorded identity not reproduced; the message names the recorded revision, the newest this binary renders and the command env upgrade <path>."
    anchor: "3-3-the-refusal"
  - id: "R-4"
    kind: requirement
    text: "env upgrade <path> reports, and writes nothing for, the move of the recorded setup selection to the newest revision this binary renders, under the plan identity init plan computes for that revision and the recorded parameters; env upgrade <path> --plan <identity> recomputes and applies exactly that plan under init apply's rules and records the new revision; it is available whatever revision is recorded, including one this binary cannot render."
    anchor: "3-4-env-upgrade"
  - id: "I-1"
    kind: invariant
    text: "No verb other than env upgrade --plan with its reviewed identity, and init apply on a repository with no recorded selection, records a profile revision different from the one recorded before it ran."
    anchor: "3-5-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "A repository recording a renderable older revision plans a parameter change at that revision, writing only what the parameter changes; one recording a revision newer than the binary, one older and not retained, and one whose recorded identity is not reproduced each refuse naming env upgrade and both revisions, writing nothing; env upgrade reports the move without writing, applies it only with its identity, refuses a stale identity, and records the newest revision; a fresh repository plans the newest revision."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/src/flow.rs"
      - "crates/statecraft-cli/src/main.rs"
---

# 143: init plan keeps the declared profile revision; env upgrade is the explicit upgrade

## 1. Purpose

`Profile::registered()` in `crates/statecraft-home/src/setup.rs` is one
profile at one revision, `REVISION`, and `init plan` renders it whatever
the repository records. A recorded older revision is therefore always an
upgrade, and a parameter change cannot be planned without one. The only
older text the binary keeps is the revision 34 CI workflow, under
`profiles/retained/`, which spec 086 section 3.4 uses to recognize a
runner edited by hand, never to render a plan.

Issue #680 (from #437 item 4): rustev, at revision 27, changed one
parameter, and the plan was an upgrade to revision 28 that rewrote 12
managed files. The workaround was building statecraft-cli at the commit
that rendered revision 27. Issue #437 item 3 is the same defect from the
other side: a binary older than the recorded revision refused with an
unknown-parameter message instead of saying that the binary is behind.

## 2. Territory

No file is claimed. The revision choice and the renderable list are in
`crates/statecraft-home/src/setup.rs` and `flow.rs` (spec 002's directory
unit); the `env upgrade` verb is in `crates/statecraft-cli/` (spec 006's)
and the environment operation it calls in `crates/statecraft-environment/`
(spec 002's). The implementing change declares its additive `extends`
edges; a draft declares none.

## 3. Behavior

### 3.1 The declared revision is kept

The declared revision is the `revision` of the setup selection the manifest
records (`.statecraft/environment.json`, `project.setup`). When there is
one, `init plan` and `init apply` render exactly that revision, with the
effective parameters spec 018 section 3.1 forms: the recorded ones, with a
supplied input laid over them. A parameter added by a later revision is
refused at an earlier one as an unknown parameter, naming the revision that
introduced it and `env upgrade`.

Spec 018 section 3.1 calls supplied parameters "a requested upgrade under
spec 002's existing managed reconciliation rules". From this spec that is an
upgrade of parameters only. The plan's report names the revision it renders
and, when a newer one is renderable, says so in one line naming
`env upgrade`; it never renders it.

With no recorded selection (a fresh repository, or one that never selected
a profile) the plan renders the newest revision this binary renders, as
today. A `--spine` request (spec 033) keeps the declared revision too.

### 3.2 What "can render" means

A revision is **renderable** by this binary when both hold:

1. the binary carries, for that revision, every template body and every
   rule whose outcome depends on the revision (the obligation lines, the
   prerequisites, the parameters it admits, the policy it renders); and
2. the profile identity the binary computes for that revision equals the
   `identity` the manifest records with it.

The binary states its renderable revisions as a closed list beside
`REVISION`. The newest is always on it. An older revision joins it only by
a change that carries that revision's templates and rules (the retained
revision 34 workflow alone does not make revision 34 renderable). Item 2 is
checked at every plan: a list entry whose identity does not reproduce the
recorded one is treated as not renderable, because a binary that renders
different bytes under the same number would silently change the authority
set.

### 3.3 The refusal

When the declared revision is not renderable, `init plan` and `init apply`
refuse, exit 2, before any write, with one of three messages:

```text
setup      refused   the repository declares profile revision 44; this binary renders at most 43: upgrade statecraft-cli, or run env upgrade <path> with a binary that renders 44 or later
setup      refused   the repository declares profile revision 27; this binary renders only revision 43: run env upgrade <path> to move to 43, or use a statecraft-cli that renders 27
setup      refused   the repository declares profile revision 43 with identity <recorded>; this binary renders 43 as <computed>: run env upgrade <path> to re-record it
```

No profile file is written and nothing is withheld silently. The refusal
replaces today's unknown-parameter message for a newer declared revision.

### 3.4 env upgrade

`env upgrade` keeps what it does today for adapters (spec 002 section 3.4)
and gains the setup profile:

- `env upgrade <path>` plans the move of the recorded selection from its
  revision to the newest this binary renders, with the recorded parameters,
  exactly as `init plan` would plan that revision on a fresh selection, and
  reports it: both revisions, every write and withheld path, the obligation
  lines of each revision passed over, and a plan identity
  `setup-upgrade:<digest>` computed as spec 018 section 3.5's. It writes no
  profile file.
- `env upgrade <path> --plan <identity>` recomputes that plan, refuses
  before any write when the identity differs, and otherwise applies it under
  `init apply`'s rules (managed reconciliation, drift withheld, manifest
  last) and records the new revision and identity.

It is available whatever revision is recorded, including one this binary
cannot render under section 3.2, because it renders only the newest. When
the recorded revision is already the newest and its identity reproduces,
it reports nothing to do for the profile. A recorded revision newer than
the binary renders refuses, as in section 3.3's first message.

### 3.5 What does not change

Every revision's own content, the managed reconciliation rules, drift
withholding, the plan identities of spec 018 and spec 033, and the adapter
half of `env upgrade` are unchanged. A revision spec's sentence that a
project "upgrades in one ordinary plan" now means the plan `env upgrade`
makes.

## 4. Out of scope

- Retaining older revisions so that they become renderable; section 6.
- Downgrading to an older revision.
- `init plan --revision <n>`; issue #437 item 4 offered it, and the declared
  revision is the only one `init plan` renders.

## 5. Resolved decisions

**2026-12-10 (owner's decision): keep the declared revision.** `init plan`
keeps the profile revision the repository declares and a parameter change
never upgrades it; `env upgrade` is the explicit step to the newest revision
this binary renders and is always available; when the binary cannot render
the declared revision, `init plan` refuses and names `env upgrade`, with no
silent upgrade. "Can render" is recommended as section 3.2: renderable when
every template and behavior for that revision is still present, which the
recorded identity proves. The owner confirmed the recommendation in session
on 2026-12-10 (issue #680).

**2026-12-10: renderable is proved by the identity.** Holding a template
with the right revision number is not enough: the profile identity is the
content digest the policy and the manifest already carry, so reproducing it
is the one test that the bytes are the ones the repository adopted.

**2026-12-10: `env upgrade` takes a plan identity.** A profile upgrade is a
change to the authority set; it gets the same reviewed-plan consent as
`init apply`, rather than writing on the first invocation.

**2026-12-10 (owner's decision): no older revision is kept renderable.**
Former section 6 item 1. The owner took the recommendation: the list holds
the newest, so a repository behind it runs `env upgrade` before a parameter
change, and the refusal says so. Retaining a revision is its own change when
an adopter needs one.

**2026-12-10: choices of the implementation.** The design was silent on
each; none changes a requirement. `env upgrade` runs the profile half first,
through the initialization flow in an upgrade mode, then the adapter half,
so a refused identity stops both before any write. The identity is
`setup-upgrade:` and spec 018's setup plan identity for the newest revision;
any other form after `--plan` is a usage error, and `init apply` does not
take it. The refusal's `<path>` is the target as given; in the report it is
the plan step, printed as section 3.3's line. With nothing to move (no
recorded selection, or the newest reproduced) `--plan` refuses. The JSON
answer keeps the adapter fields and adds `setup`; when the adapter half
errors after the profile half, it carries `environmentError` beside `setup`.
Section 3.1's
unknown-parameter refusal at an earlier revision and its newer-revision line
cannot arise while the list holds the newest alone; the line is rendered
when a plan is given an older profile. For the same reason V-1's renderable
older revision is tested against a stated list (`Profile::declared_among`),
and the registered list is tested as holding the newest.

## 6. Open for the owner

1. **How many older revisions a binary keeps renderable.** Closed by the
   owner on 2026-12-10 (section 5): none; the list holds the newest. Kept as
   a numbered entry so later references stay stable.

## Verification

Each line is one command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-home --locked --test setup_upgrade the_declared_revision_is_kept_
cargo test -p statecraft-home --locked --test setup_upgrade an_unrenderable_declared_revision_refuses_
cargo test -p statecraft-cli --locked --test setup_profile env_upgrade_moves_the_profile_
```
