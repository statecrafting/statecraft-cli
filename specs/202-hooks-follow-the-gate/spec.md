---
id: "202-hooks-follow-the-gate"
title: "The delivered hooks refuse an unresolved claim only where the project's gate does"
status: approved
implementation: complete
created: "2026-12-27"
summary: >
  A project may set `governance.fail_on_unresolved` to false (spec 010): its CI
  gate then reports a claim whose unit does not exist yet and does not refuse
  it. The hooks this product delivers ignore that setting, so in such a project
  they refuse every pull request that CI would accept, and they say that the
  corpus does not validate. This spec makes the hooks follow the setting the
  gate runs with, read from the project's default branch and never from the
  working tree, and makes the refusal name the unresolved claims and their
  count. Where the setting cannot be read, the hooks stay strict.
amends:
  # Contract 4 of section 3.23: a verdict that includes an unresolved claim.
  - "008-harness-delivery"
  # Section 3.2 item 3: the hooks always pass the flag.
  - "010-profile-unresolved-claims"
  # Section 3.4: when a finding is an unresolved claim.
  - "029-one-resolved-judge"
depends_on:
  - "008-harness-delivery"
  - "010-profile-unresolved-claims"
  - "029-one-resolved-judge"
extends:
  # The hooks and their tests. Spec 002 establishes this crate.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
obligations:
  - id: "R-1"
    kind: requirement
    text: "A delivered hook refuses, or reports as refused, an unresolved claim unless the project's gate at the tip of the remote's default branch, as last fetched, sets FAIL_ON_UNRESOLVED to false."
    anchor: "3-1-the-setting"
  - id: "I-1"
    kind: invariant
    text: "No uncommitted edit, local commit, branch, command argument or environment variable changes which setting a hook reads, and a setting that is absent, unreadable or malformed is read as true."
    anchor: "3-2-where-it-is-read"
  - id: "R-2"
    kind: requirement
    text: "Every other refusal of the hooks stays as it is under either value."
    anchor: "3-3-what-false-changes"
  - id: "R-3"
    kind: requirement
    text: "A refusal over unresolved claims names them as that, with their count; it never says that the corpus does not validate or that a tree is stale."
    anchor: "3-4-what-the-hooks-say"
---

# The delivered hooks refuse an unresolved claim only where the project's gate does

## 1. Purpose

Spec 010 lets a project approve a spec before it is built. With
`governance.fail_on_unresolved: false`, the gate runs `index check` without
`--fail-on-unresolved` and only reports each claim that does not resolve yet.
Spec 010 left the delivered hooks strict. So the hook in front of
`gh pr create` refuses there what CI accepts, every time, and the only way past
it is to go around the hook.

It also gives the wrong reason. The engine counts an unresolved claim as a
warning. Spec 029 section 3.4 looks for an error, finds none, and reports a
corpus that does not validate.

## 2. Territory

This spec establishes no file. It changes the hooks under
`crates/statecraft-home/harness/hooks/` that run `check`, and their tests in
the same crate, which spec 002 establishes, through the corrective `extends`
edge.

## 3. Behavior

"The gate" is the project's rendered `scripts/statecraft/gate.sh`. "The
setting" is its line `FAIL_ON_UNRESOLVED=true` or `FAIL_ON_UNRESOLVED=false`,
which the profile renders from `governance.fail_on_unresolved`.

### 3.1 The setting

A hook reads the setting from the gate, because that line is what CI obeys. It
does not read the setup block or the recorded policy, which only say what the
gate was rendered from.

| The gate on the default branch | The hook runs |
|---|---|
| one line that sets `true` | `check --fail-on-unresolved` |
| one line that sets `false` | `check` |
| no such line, more than one, or any other value | `check --fail-on-unresolved` |
| no such file, or a read that failed | `check --fail-on-unresolved` |

A hook reads the line as text. It never runs the gate to learn the setting.

### 3.2 Where it is read

CI takes the gate from the base of the pull request, never from the candidate.
A hook does the same as nearly as it can without a network: it reads the file
from the commit at the tip of the remote's default branch, as last fetched.
That branch is the one the remote's own `HEAD` names, else `main`.

- The working tree, the index and local commits are not read. An edit there
  changes nothing in the hook until it is merged and fetched.
- `$SPEC_SPINE_DEFAULT_BRANCH` and the base named in the command are not used
  for this. Either could point at a branch that carries the edit.
- A project whose remote was never fetched has no such commit. The hook is
  strict there.

A branch that was not fetched lately can give an older value. CI reads the
current one and decides.

### 3.3 What `false` changes

Only the flag goes. A corpus that does not validate, a stale tree, a read that
was not performed, an engine the pin does not admit, uncommitted derived files
and the coupling gate refuse as before. The engine must still be one whose
`check` carries the flag, under either value.

### 3.4 What the hooks say

1. **The class.** This replaces one sentence of spec 029 section 3.4 for a
   check that was run with `--fail-on-unresolved`. A `finding` whose registry half validates, whose two halves are fresh and
   whose index half counts at least one unresolved unit is an unresolved
   claim, whether the engine counts it as an error or as a warning. The
   precedence of the other classes stays.
2. **The refusal.** It says how many claims are unresolved, that the project's
   gate refuses them, and that `spec-spine index diagnostics` lists them. Where
   the engine gives no count, it says so.
3. **Under `false`.** The hook that gates a pull request says how many claims
   are unresolved, that the project's gate reports them without refusing, and
   the commit it read the setting from. The hooks that only report do the same.
4. **A strict fallback.** Where a claim is refused and the setting was absent,
   malformed or not readable, the refusal says which, and that strict is the
   default.
5. **An engine the pin does not admit** keeps its own refusal: the check was
   not performed, the pin, and each engine passed over with its version. It is
   never worded as a finding about the corpus.

### 3.5 Observable negative cases

Each case has fresh trees, a corpus that validates, and one unresolved claim.

| Case | Required behavior |
|---|---|
| The setting is `true` | Refused; the text says one unresolved claim and does not say that the corpus does not validate |
| The setting is `false` | Not refused for the claim; the text says one unresolved claim and names the commit |
| The line is absent, doubled, or sets another value | Refused, saying which |
| The default branch has no gate, or was never fetched | Refused, saying which |
| `true` on the default branch; `false` in the working tree, in the index or in a local commit | Refused |
| `true` on the default branch; an environment variable or the command names a branch with `false` | Refused |
| `false`, and a stale tree or a corpus that does not validate | Refused for that reason |
| `false`, and no engine that the pin admits | Refused as a check not performed |

## 4. Out of scope

- The gate, the profile and the value any project chooses.
- The gate's other steps that the hooks do not run, such as `lint` and
  coverage. CI judges those.
- Registering the hooks, which stays the operator's consent (spec 008
  section 3.24), and removing the hooks a project already carries.

## 5. Resolved decisions

**2026-12-27 (drafting): the gate's line, not the recorded policy.** Both carry
the value. Only the line decides what CI does, so a difference between them
cannot make a hook judge otherwise than CI.

**2026-12-27 (drafting): the default branch, not the merge base.** CI reads the
tip of the base branch. The merge base would keep an old value on a long-lived
branch after the project changed it.

**2026-12-27 (drafting): no acceptance is replaced.** The acceptance commands of
specs 008, 010 and 029 stay as they are and must still pass, so this spec
declares no `amends_verification`. Their fixtures have no fetched default
branch, where section 3.2 keeps the hooks strict.

## 6. Open for the owner

Nothing is open.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-home --locked --test harness_hooks unresolved_setting_
```
