---
id: "103-judge-reads-its-inputs"
title: "A judge session is granted read access to its own inputs"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 002, 082 and 089. The provider denied every live judge the
  read of its inputs, which sit outside its working directory. The launch now
  names the session directory, and only it, by the provider's
  additional-directory argument, and the record names the directory granted.
amends:
  - "002-environment-lifecycle"
  - "082-judges-and-decision"
  - "089-adapter-tool-classes"
extends:
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The judge launch passes the argument; what a judge reads changes.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "004-execution-adapter"
  - "006-command-surface"
  - "082-judges-and-decision"
  - "089-adapter-tool-classes"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A judge session is launched with the provider's additional-directory argument exactly once, naming its own session directory as the prompt names it, and with no other additional directory; its working directory stays the workspace."
    anchor: "3-1-the-grant"
  - id: "I-1"
    kind: invariant
    text: "The grant is an argument of the launch and never a settings key or a permission mode: the judge's settings document stays the deny floor and the run's hooks with no permission mode and no additional directory, and its tool set stays the reading class of spec 089."
    anchor: "3-1-the-grant"
  - id: "R-2"
    kind: requirement
    text: "The judge-session outcome record names the directory granted, beside the verdict it brackets."
    anchor: "3-3-the-record"
  - id: "R-3"
    kind: requirement
    text: "A builder's launch, and a launch restricted to the reading class for any purpose other than a judge session, carries no additional-directory argument unless an approved spec names one for it."
    anchor: "3-4-every-other-launch"
  - id: "I-2"
    kind: invariant
    text: "A judge session whose provider still denies a call reads no-verdict, judge-refused, as spec 082 section 3.4 says; the grant changes what is denied and never how a denial is read."
    anchor: "3-2-what-the-grant-widens"
  - id: "V-1"
    kind: verification
    text: "A judge session whose provider answers only when the launch names exactly its session directory once returns its verdict, and the outcome record names that directory; the builder's launch in the same run carried no grant; a plain invocation and one restricted to reading carry none and the builder adds exactly one; a judge session whose provider reports a denied read is no-verdict, judge-refused."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter-claude-code/src/spawn.rs"
      - "crates/statecraft-home/src/judge.rs"
      - "crates/statecraft-cli/src/judging.rs"
---

# 103: A judge session is granted read access to its own inputs

## 1. Purpose

Spec 082 section 3.3 makes the workspace a judge session's working directory
and puts its six inputs in the session's directory, inside the attempt's
exchange directory and outside the workspace. The session has no permission
mode (its third row), and spec 089 section 3.4 names `--tools` and
`--strict-mcp-config` as the only arguments a restricted launch adds. So in
`--print` mode the provider's own permission check denies the first read of
an input, the denial is a refusal, and every judge started live ended
`no-verdict`, `judge-refused` (section 5).

## 2. Territory

No file is claimed. The argument is built by the invocation of
`crates/statecraft-adapter-claude-code/` (spec 004's), passed by the judge
launch in `crates/statecraft-home/` (spec 002's) and recorded by the
`judge-session` outcome `crates/statecraft-cli/` (spec 006's) appends.

## 3. Behavior

### 3.1 The grant

A judge session is launched with the provider's additional-directory
argument, `--add-dir` and one path, once. The path is the session's own
directory, written as the prompt names it. Nothing else is added: not the
attempt's exchange directory, not another session's, not the product home.

The grant is an argument of the launch, as `--tools` is, and not a settings
key: the judge's settings document is unchanged (spec 082 section 3.3, third
row), and the session payload still carries no
`permissions.additionalDirectories`, which stays the user's key. The judge
has no permission mode, and its tool set is spec 089's reading class,
checked against the init event as before.

The working directory stays the workspace, as spec 082 section 3.3 fixes:
a judge reads the candidate's tree to check the diff and the spec (spec 089
section 5), which is intended and unchanged. The other choice would need a
grant for the workspace and would move what a finding's path is relative to.

### 3.2 What the grant widens

Measured on 2.1.337 with no permission mode (section 5), the provider treats
the added directory as it treats the working directory:

| Call | Working directory | Added directory | Its parent or a sibling |
|---|---|---|---|
| `Read`, `Glob`, `Grep` | allowed | allowed | denied |
| `Write` | asked, so denied in `--print` | asked, so denied in `--print` | not measured |

So the grant widens reading to the session directory and nothing else, and
does not by itself make that directory writable.

The residual. The grant reaches whatever the provider permits in its working
directory: a session given a mode that approves edits, and a writing tool,
could write there by the provider's check. A judge is given neither, and
neither is what bounds it: its confinement lists the exchange directory as
readable and not writable (spec 082 section 3.3, first row), and spec 089
section 3.3 says the restriction is not the boundary. Everything in the
directory is readable: the six inputs and, while the session runs, the
settings file the supervisor writes there (the deny floor and the run's
hooks), all written by this product. A call the provider still denies is a
refusal, and the verdict is `no-verdict`, `judge-refused`, as before.

### 3.3 The record

The `judge-session` outcome that brackets a launched session's verdict gains
`grantedDirectory`, the path the launch passed.

### 3.4 Every other launch

A builder's launch, and a launch restricted to reading for any other
purpose, passes no additional-directory argument until a spec names one.

### 3.5 The amended specs

Spec 082 section 3.3 and spec 089 section 3.4 gain section 3.1's argument
for a judge session, and the judge launch in spec 002's crate passes it.
No acceptance command of the amended specs is replaced, so this spec
declares no `amends_verification`.

## 4. Out of scope

- A judge's permission mode, the deny floor and the hooks.
- Moving the inputs into the workspace, which would put them in the
  candidate's tree.
- The Codex adapter, which declares no tool classes (spec 089 section 3.5).

## 5. Resolved decisions

**2026-12-04: the measurement.** Run `091-provider-qualify` attempt 4, check
`spec-conformance`: three judge sessions on 2.1.337, each `no-verdict`,
`judge-refused`. Reproduced outside the product with the judge's argument
vector, settings document and inputs of the recorded digests: the init event
listed `Glob`, `Grep`, `Read` and mode `default`; the first `Read` of
`frame.md` was denied, with one `permission_denials` entry. With `--add-dir`
naming the session directory all six inputs were read, nothing was denied
and a well-formed `no-findings` block came back. A second probe, user
settings excluded and `Write` added: both writes were denied, the read in the
added directory allowed, a sibling's read and the parent's `Glob` denied,
and a symbolic-link path and its resolved form both read. Under user
settings that set `bypassPermissions` the write succeeded: the residual of
section 3.2.

**2026-12-04: an argument, not a settings key.** The provider also reads
`permissions.additionalDirectories`, but the judge's document is fixed by
spec 082 section 3.3 and the payload never carries that key.

**2026-12-04: implementation.** `Invocation::with_additional_directory` adds
`--add-dir` and the path; `statecraft_home::judge::launch` calls it with the
session directory after the restriction, and `Ended::granted_directory`
becomes the outcome's `grantedDirectory`. The tests' provider stands in for
the permission check; the live proof is the next judge session of run
`091-provider-qualify`.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-adapter-claude-code --locked --lib spawn::tests::judge_grant_
cargo test -p statecraft-cli --locked --test review_run judge_grant_
```
