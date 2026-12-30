---
id: "207-verified-engine-only"
title: "On a runner, the engine that judges is a verified release or the job fails"
status: approved
implementation: in-progress
created: "2026-12-29"
summary: >
  Amends spec 191. A judging job installs spec-spine from its released archive,
  accepted by build provenance, and spec 191 lets cargo build the published crate
  where no released archive exists for the runner. That build is checked by no
  provenance. A new profile revision removes it on a runner: the download is
  retried, and after that the job fails and says why. The engine of a commit that
  pins another version is installed by the same rule. A successful install names
  the version and the commit it was built from. A person's machine keeps cargo.
amends:
  - "191-the-gate-takes-its-tools-from-the-base"
extends:
  # The installer, the gate script, the profile's revision and their tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # One test that runs the installer as a person does.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "076-pinned-download-retry"
  - "110-profile-tool-arch"
  - "191-the-gate-takes-its-tools-from-the-base"
obligations:
  - id: "R-1"
    kind: requirement
    text: "On a runner, every spec-spine that gives a verdict is the released archive of the exact pinned version, accepted only with the build provenance spec 191 asks for; no job on a runner builds it with cargo or takes it from anywhere else."
    anchor: "3-1-on-a-runner"
  - id: "R-2"
    kind: requirement
    text: "The archive's download is attempted at most five times, with pauses of 5, 10, 20 and 40 seconds; an answer that the release or the archive does not exist is not retried, and neither is a verification that fails."
    anchor: "3-2-what-is-retried"
  - id: "R-3"
    kind: requirement
    text: "Where no verified archive is installed, the job fails with one line that names the version and the reason: a machine with no released archive, a missing tool or token, a release or archive that does not exist, a download that failed five times, or a verification that failed."
    anchor: "3-3-a-plain-failure"
  - id: "R-4"
    kind: requirement
    text: "The engine of a commit that pins another version than the head is installed on a runner by the same rule, and every engine the per-commit step needs is installed before that step runs anything of the candidate's."
    anchor: "3-4-the-engine-of-each-commit"
  - id: "R-5"
    kind: requirement
    text: "A successful install of the released archive prints one line that names the version and the commit its provenance names."
    anchor: "3-5-what-a-success-says"
  - id: "I-1"
    kind: invariant
    text: "On a person's machine the engine is installed as before, by cargo at the exact pin; every other rule of spec 191 is unchanged."
    anchor: "3-6-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "With recording stand-ins for gh, cargo and sleep, the rendered installer on a runner installs a verified archive and names its version and commit; succeeds after failed downloads; fails after five, and at once for a missing release, a missing archive, failed provenance, a commit not on main, an unsupported machine, a missing gh and a missing token; and never calls cargo in any of these. The per-commit step does the same for a commit with another pin, before anything of the candidate's runs. Off a runner cargo is called as before."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/install-spec-spine.sh"
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/gate.sh"
---

# 207: On a runner, the engine is a verified release

## 1. Purpose

Spec 191 takes the engine that judges a candidate from spec-spine's release, and
accepts it only when its build provenance names that repository's release
workflow, the pinned version's tag and a commit on `main`. Its section 3.2 item 3
has one other way in: where no released archive exists for the runner, cargo
builds the published crate.

Cargo checks that build against the registry's checksum and the crate's own lock
file. Nothing checks which commit or workflow the crate came from. So a verdict
can rest on an engine held to less than the rule beside it asks.

The other way in is also of little use. spec-spine publishes archives for Linux
x86_64 and aarch64, and spec 110 already fails four of the profile's jobs on every
other machine. A download can fail for a moment, and the answer to that is to try
again.

## 2. Territory

This spec claims no unit. The change edits, in spec 002's directory
`crates/statecraft-home/`, the profile's `install-spec-spine.sh` and `gate.sh`,
its revision and that revision's line, and their tests, under an `extends` edge
the implementing change adds.

## 3. Behavior

### 3.1 On a runner

A runner is a machine where `GITHUB_ACTIONS` is `true`, as today.

In section 3.2 of spec 191, item 3 is withdrawn, and in its R-1 so are the words
"or built by cargo from the published crate where no released binary exists for
the runner". Items 1, 2, 4 and 5 stand. The archive of the exact pinned version is
downloaded, its provenance is verified, and only then is it unpacked.

### 3.2 What is retried

The download is attempted at most five times, with spec 076's pauses of 5, 10, 20
and 40 seconds before attempts two to five. A failed attempt leaves no file.

- *Not retried:* an answer that the release does not exist, or that it holds no
  archive of that name. That is a wrong pin or a withdrawn release, and is read at
  once.
- *Retried:* every other failed download.
- *Never repeated:* the verification. An archive that does not verify is refused
  the first time.

A retry admits nothing that a first attempt would not: the same provenance is
asked of whatever arrives.

### 3.3 A plain failure

Without a verified archive the job fails, installs nothing, and prints one line
that names the pinned version and what was missing:

| What was missing | Exit |
|---|---|
| the machine is not one spec-spine publishes a Linux archive for; the line names the machine and the two that are | 2 |
| `gh`, or `GH_TOKEN` | 2 |
| the release, or its archive for this machine | 4 |
| a download, after five attempts | 4 |
| the provenance, or its commit on `main` | 4 |

The codes keep their meaning: 2 is something the operator supplies, and 4 is a
step that failed.

### 3.4 The engine of each commit

With `governance.gate_each_commit`, each commit is judged by the version its own
`spec-spine.toml` pins, so a pull request that moves the pin needs two. On a
runner the second is installed by sections 3.1 to 3.3, by the installer read at
the base.

The step first installs every version its commits need, and only then judges the
first commit, because judging one can run its code. A version that cannot be
installed refuses each commit that pins it, and the reason is printed with that
commit.

### 3.5 What a success says

After the archive is verified and installed, one line names the version and the
full commit its provenance names, for example:

```text
spec-spine 0.34.0 installed: verified release, built from 653c4735c2e1eef7f92f02986894723a0bae79c1 on main
```

### 3.6 What does not change

On a person's machine `make tools`, and a per-commit check run by hand, install
the pinned version with cargo as before. No verdict that a pull request rests on
comes from there. In spec 191, R-2 and section 3.3 therefore speak of cargo's
build of the engine on a person's machine, and the judged toolchain file still
governs it.

The pin, the tracked or linked `.bin`, the toolchain file and the rule that a pin
may not go below the base's are read as before. A repository at an earlier
revision keeps its behaviour until its explicit upgrade, and the pull request
that upgrades it is judged by the gate it replaces.

A repository whose pin has no release that verifies cannot pass on a runner. Of
the releases 0.28.0 to 0.34.0, measured on 2026-12-29 with the Linux x86_64
archive, all but 0.30.0 verify. The commit 0.30.0 was built from is not on
spec-spine's `main`, and spec 191's rule already refuses it.

## 4. Out of scope

- A person's machine, as section 3.6 says.
- The other tools the profile installs, which specs 044, 076 and 110 govern.
- A released archive for another machine, which is spec-spine's to publish.
- Repeating a failed read of the provenance itself. It is refused, as today.

## 5. Resolved decisions

**2026-12-29 (the owner, "go with recommended"): the managed installer loses its
fallback to a `cargo install` that no provenance covers.** The download is
retried, and after that the script fails plainly. It comes in a later profile
revision than 53. Not chosen: to keep the fallback.

**2026-12-30 (the owner, "decisions: go with recommended"): the former section
6.**

1. *A person's machine keeps cargo*, as section 3.6 says. The gate that decides
   runs on a runner, and the change would make `gh` and a login necessary to work
   on a repository at all. Not chosen: the same rule everywhere, with the macOS
   archives added.
2. *The engine of each commit is installed by the same rule*, as section 3.4
   says. Without it a verdict could still rest on an engine that no provenance
   covers. Not chosen: the rule for the head's engine alone.
3. *A runner with no released archive fails*, as section 3.3 says. Four of the
   profile's jobs already fail there, so no repository loses a runner that works
   today. Not chosen: a parameter that allows cargo's build on such a runner.

**2026-12-30: choices the implementing change made where this spec is silent.**

- It is revision 54, and alone in it.
- On a runner the installer replaces an engine that is already in `.bin`. The
  engine's own version says nothing of where it came from. A workflow of a
  project's own that runs the installer on a runner therefore gives it `GH_TOKEN`.
- `gh` exits 1 for every failed download. Its two sentences `release not found`
  and `no assets match the file pattern`, each a whole line, are what section 3.2
  does not retry. The line of a failed attempt quotes the first line of `gh`'s
  answer.
- An engine that could not be installed for a commit is named once at the install
  and again with each commit that pins it.

## 6. Open for the owner

Nothing is open.

## Verification

The implementing change wrote the tests.

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows verified_engine
cargo test -p statecraft-home --locked --test setup_workflows gate_trust
cargo test -p statecraft-home --locked --test setup_upgrade a_revision_fifty_three_project_
```
