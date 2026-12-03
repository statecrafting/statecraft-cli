---
id: "078-managed-session-write-grant"
title: "A managed run's session is granted the edits and commands its confinement already bounds"
status: approved
implementation: complete
created: "2026-12-02"
summary: >
  Amends spec 008 section 3.27 and spec 042 section 3.1. A
  managed run's settings carry the deny floor and no grant, because a grant
  is the user's setting; a confined attempt loads none of the user's
  settings. The two rules together leave a session that may read and may not
  write: on 2026-12-02 a run of spec 075 had all seven of its edits and
  commands refused and changed nothing. This spec has the run's settings
  carry a permission mode, bounded by the confinement and the deny floor,
  reports it in the posture, and stops labelling a default refusal as a deny
  rule.
amends:
  - "008-harness-delivery"
  - "042-per-run-provider-configuration"
  - "004-execution-adapter"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: corrective }
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  - { spec: "002-environment-lifecycle", unit: { kind: file, path: "scripts/acceptance/managed-session.sh" }, nature: corrective }
depends_on:
  - "004-execution-adapter"
  - "008-harness-delivery"
  - "042-per-run-provider-configuration"
  - "015-managed-session-evidence"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A managed run's settings document carries a permission mode under which the session edits files and runs commands without an approval prompt, beside the deny floor and the run's hooks."
    anchor: "3-1-the-grant"
  - id: "R-2"
    kind: requirement
    text: "The grant is carried only by a managed run's document for a launch whose confinement was admitted; the session payload an unmanaged session receives is unchanged and carries no grant."
    anchor: "3-2-where-the-grant-is-carried"
  - id: "R-3"
    kind: requirement
    text: "The attempt's posture states the mode granted and the mode the provider's init event reports; when they differ the supervisor decides the attempt refused."
    anchor: "3-3-the-grant-is-observed-not-assumed"
  - id: "R-4"
    kind: requirement
    text: "A refusal record is labelled permission-deny-rule only when the init event reports the granted mode; otherwise it is labelled permission-denial, which attributes no mechanism."
    anchor: "3-4-the-refusal-label"
---

# 078: A managed run's session is granted the edits and commands its confinement already bounds

## 1. Purpose

Two approved rules meet badly. Spec 008 section 3.27 delivers a managed session's
settings as the deny floor and nothing else: no allow entry and no default mode,
because those are the user's to set. Spec 042 section 3.1 gives a confined
attempt a fresh provider configuration directory, and its rule 4 says the
operator's user-global settings are not loaded there. So the user's grant
never arrives and the product supplies none.

A session started that way runs with the provider's default permissions and
nobody to answer a prompt. It reads; every edit and every command that is not
plainly read-only is refused. On 2026-12-02 the first run of a real spec from
a checkout (`run . 075-envelope-dependency-moves`, provider 2.1.334, this
repository at `04df6e08`) recorded seven refusals, five `Edit` and two
`Bash`, left the workspace unchanged, and was decided `refused`. Whatever
the operator's own settings grant, the session never saw them.

The refusals were recorded as `permission-deny-rule/Edit`. No deny rule names
`Edit`: the floor is eight `Bash` patterns. Spec 004 section 3.11 has the
adapter report `permission_denials` verbatim, and the label it adds claims a
mechanism the entry does not show.

## 2. Territory

- `crates/statecraft-home/` (spec 002's, extended): the managed run's
  settings document and its tests.
- `crates/statecraft-adapter-claude-code/` (spec 004's, extended): the init
  event's mode in the posture, and the refusal label.
- `crates/statecraft-adapter/` (spec 004's, extended): the posture record's
  field for the mode granted and the mode reported, and its rendering.

Those three carry the behavior. Two more units are extended for test
fixtures only, and for the one call that hands the adapter's observation to
the posture:

- `crates/statecraft-cli/` (spec 006's, extended): the fake providers of its
  tests, and that call in the launch.
- `scripts/acceptance/managed-session.sh` (spec 002's, extended): the fake
  provider its synthetic preflight writes.

The last three were added with the implementation; section 5's entry of
2026-12-02 on the choices made there says why.

## 3. Behavior

### 3.1 The grant

A managed run's settings document carries, beside the deny floor and the
run's hooks, a permission mode under which the session edits files and runs
commands without an approval prompt. For Claude Code that is
`permissions.defaultMode` with the value `bypassPermissions`.

What bounds the session is unchanged and is not this mode: the confinement of
spec 004 section 3.18, the constructed environment of section 3.6, the
protected evidence boundary, and the deny floor, whose rules the provider
applies under this mode as under any other (the 2.1.318 `denied` capture was
taken under it). The mode removes a prompt nobody is present to answer; it
grants no path and no credential the confinement withholds.

### 3.2 Where the grant is carried

Only in the document a managed run builds for one launch (spec 015 section
3.32 rule 25), and only when that launch's confinement was admitted. The
session payload that `session payload` prints, and that an unmanaged session
or a qualification control is bound to, is the floor alone and its bytes do
not change. A launch with no admitted confinement is refused before any
process is created, naming the missing boundary; it is never started with
the grant and without the boundary.

### 3.3 The grant is observed, not assumed

The provider's init event names the permission mode in force. The attempt's
posture states the mode granted and the mode reported. When the reported mode
is absent or is not the granted one, the supervisor decides the attempt
`refused` and says so, whatever the session went on to do: a session that ran
under another mode is not the session this spec describes.

### 3.4 The refusal label

A `permission_denials` entry is still reported verbatim. Its guard label is
`permission-deny-rule/<tool>` only when the init event reported the granted
mode, where a deny rule is the one thing that refuses. In every other case
the label is `permission-denial/<tool>`, which says a tool call was refused
and attributes no mechanism. The count and the supervisor's decision are
unchanged: any refusal still fails the attempt.

### 3.5 The amended specs' acceptance

No acceptance command of spec 004, 008, 015 or 042 is replaced, so this spec
declares no `amends_verification`. Their blocks name test targets
(`negative_cases`, `settings_transport`, `settings_modification` and the
rest), and every one of them keeps running. Where 3.1 or 3.4 changes what a
target asserts, the implementation changes that assertion in the same pull
request, and the target must pass there.

## 4. Out of scope

- The Codex adapter. Its sessions take their approval policy another way;
  whether it has the same gap is measured separately.
- Loading any of the operator's provider settings into a confined attempt.
  Spec 042 section 3.1 rule 4 stands.
- An allow list derived from the command allowance of spec 004 section 3.17.
  Section 5 records why this spec does not take that route.
- The harness requirement and the adapter's qualification record, which the
  same run reported as absent. They decide whether a run is qualified, not
  whether it can write.

## 5. Resolved decisions

**2026-12-02: a mode, not an allow list.** The alternative is an allow rule
for file edits plus one `Bash(<program>:*)` rule per program of the command
allowance. It reads as narrower and is not a boundary: the provider matches
allow rules against command text, a session composes commands (`cd`, pipes,
`sh -c`), and the two refused commands of the measured run were both
compositions of allowed programs. It would refuse ordinary work and still
bound nothing the confinement does not. The confinement is the boundary this
product measures; the deny floor is the evidence-bearing refusal.

**2026-12-02: the product carries the grant, not the user.** Spec 008 leaves
the mode to the user because an unmanaged session is the user's. A managed
run is started by the supervisor inside a boundary the supervisor built, with
the user's settings deliberately absent, so there is no user setting to defer
to. The unmanaged payload keeps spec 008's rule.

**2026-12-02: a mismatch refuses rather than degrades.** The grant is not a
capability a run can do without. A session under another mode either cannot
write or runs under settings this product did not supply; neither is a
result to accept.

**2026-12-02: ratification.** This pull request flips the spec from
`draft` to `approved`. The flip takes effect only through the owner's
approval of the `review-exception` environment on this pull request's run,
which the gate enforces and which is the ratification of record.
This entry records that mechanism; it is not itself evidence of the
approval.

**2026-12-02: choices made in the implementation, which the text left
open.** *Three more units.* Section 2 as ratified named two crates,
`crates/statecraft-home/` and `crates/statecraft-adapter-claude-code/`. The
implementation touches two more and one script, so this spec also extends
`crates/statecraft-adapter/`, `crates/statecraft-cli/` and
`scripts/acceptance/managed-session.sh`, and section 2 now lists all five. The posture of section 3.3 is the
`Posture` record of spec 004 section 3.7, which lives in the first: it gains
the mode granted and the mode reported, and its rendering one line for them.
The launch in the second hands the adapter's observation to that record. The
fake providers of the second's tests, and the one the script's synthetic
preflight writes, reported the default mode to every managed run, which
section 3.3 refuses; they now report the mode the settings document they are
handed grants, as a provider honoring that document does, and the default
where it grants none. One assertion there changed, under section 3.5: an
unrequired project's run is given the floor and the grant, no longer the
floor alone. No check, refusal or approval in the script changed. *How the adapter learns the grant.* The document is the one carrier
(section 3.2), so the adapter reads the grant from it: a settings document
that is the invocation's settings plus `permissions.defaultMode:
bypassPermissions` is accepted and makes that mode the invocation's; any
other mode is refused as a document that is not the invocation's. The
adapter refuses to start a session with the grant in an environment that
carries no admitted confinement. *The granted mode, for the label.* Section
3.4's "the granted mode" is read as the constant `bypassPermissions`, so the
label depends on what the init event reported and on nothing else: a session
given no grant that reports that mode is labelled `permission-deny-rule` too.
*The mismatch.* It is one refusal event under the guard `permission-mode`,
placed before the terminal event, which the supervisor counts as it counts
any other. *No init event.* A stream with no init event reported no session;
it is already `interrupted` under `NoInit` and is not also refused under
section 3.3, which judges a session that reported itself. An init event that
names no mode is refused.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --locked --lib a_managed_run_document_carries_the_grant
cargo test -p statecraft-home --locked --lib the_session_payload_carries_no_grant
cargo test -p statecraft-adapter-claude-code --locked --lib a_refusal_under_another_mode_attributes_no_mechanism
```
