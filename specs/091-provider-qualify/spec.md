---
id: "091-provider-qualify"
title: "provider qualify writes the qualification record for a provider version after a passing golden comparison"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 002, 004, 006 and 052. A provider version's qualification
  record is built by the library only from a qualifiable golden comparison,
  but no verb calls it, so after every provider update the record is written
  into the product home by hand. This spec adds `provider qualify`: it runs
  `provider compare`'s comparison and, only when the version is qualifiable,
  appends one record for it, atomically and under a lock. It runs no suite,
  launches no provider and reads no credential.
amends:
  - "002-environment-lifecycle"
  - "004-execution-adapter"
  - "006-command-surface"
  - "052-provider-golden-captures"
extends:
  # The append operation: the lock, the strict read, the duplicate rule and
  # the atomic write of the qualification file.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The adapter crate's manifest: the `rustix` line the lock needs.
  - { spec: "004-execution-adapter", unit: { kind: file, path: "crates/statecraft-adapter-claude-code/Cargo.toml" }, nature: additive }
  # The verb's binding, its row in the command table and its answer.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "004-execution-adapter"
  - "006-command-surface"
  - "025-injection-qualification"
  - "052-provider-golden-captures"
  - "063-land-verbs"
obligations:
  - id: "R-1"
    kind: requirement
    text: "provider qualify appends a record only when the comparison provider compare runs on the same operands is qualifiable, and the record names the compared provider version, the adapter build that runs the verb, the suite version that build carries and the current time; it never removes or rewrites another record."
    anchor: "3-2-what-it-writes"
  - id: "R-2"
    kind: requirement
    text: "When the comparison is not qualifiable the verb exits 2, not-qualifiable, naming the provider version and every blocking scenario, and the qualification file is neither created nor changed."
    anchor: "3-3-refusals"
  - id: "R-3"
    kind: requirement
    text: "When a record with the same adapter, adapter build, provider version and suite version is already present the verb exits 0, already-qualified, and does not rewrite the file."
    anchor: "3-2-what-it-writes"
  - id: "R-4"
    kind: requirement
    text: "The file is read and written under the qualification lock, taken without waiting, and replaced by an atomic rename; a held lock, an unreadable file or a file that is not a list of records is refused and nothing is written."
    anchor: "3-4-the-lock-and-the-write"
  - id: "I-1"
    kind: invariant
    text: "provider qualify spawns no process, opens no network connection, reads no credential, and refuses inside a run attempt before any other read."
    anchor: "3-5-what-it-does-not-establish"
  - id: "V-1"
    kind: verification
    text: "With a temporary product home and synthetic captures, a qualifiable comparison appends one record beside the existing ones, a second invocation answers already-qualified with the file unchanged, a diverging capture refuses naming its scenario with the file unchanged, and a run-attempt environment, a held lock and a malformed file each refuse with nothing written."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter-claude-code/src/qualification.rs"
---

# 091: provider qualify writes the qualification record after a passing comparison

## 1. Purpose

An adapter is qualified for a provider version only by a record in the
product home's `qualifications.json` (spec 004 sections 3.4 and 3.16; spec 002
section 3.11 places the file). Spec 052 section 3.4 refuses that record while a
scenario diverges unreviewed or is missing, and spec 025 section 3.5 fixes the
suite label the record must carry, `025.3.5`. The binary reads the file, and
`qualification::record_compared` builds a record only from a qualifiable
comparison, but only tests call it. Each provider update has therefore ended
with a person editing the file after `provider compare` had already said the
version qualifies. This spec gives that act a verb.

## 2. Territory

No new crate and no new file is claimed. The implementation extends:

- `crates/statecraft-adapter-claude-code/` (spec 004's): one library
  operation in the `qualification` module that takes the product home and a
  `Comparison`, and performs section 3.4 around `record_compared`.
- `crates/statecraft-cli/` (spec 006's): the `provider qualify` binding, its
  row in the command table, owned by this spec, and its answer.

## 3. Behavior

### 3.1 The verb

```
provider qualify <captures-dir> --corpus <corpus-dir> [--json]
```

The operands are `provider compare`'s, with the same meaning and the same
usage refusal (spec 052 section 5, 2026-11-01): `<captures-dir>` is a
directory `provider capture` wrote, `--corpus` the governed fixtures
directory. `--corpus` stays required: a default would be ambient state
choosing which goldens judge a version (spec 006 section 3.6). The verb makes
the library call `provider compare` makes, so the two cannot judge the same
operands differently.

### 3.2 What it writes

When the comparison is qualifiable, the verb passes it to
`record_compared` with the suite version the binary carries
(`statecraft_adapter::manifest::SUITE_VERSION`) and the current time in UTC,
RFC 3339 to the second. The record names the compared provider version, the
adapter `claude-code` and the adapter build that runs the verb; no operand
names a version.

Under the lock of section 3.4 it reads the file. If a record with the same
adapter, adapter build, provider version and suite version is present, the
answer is `already-qualified`, exit 0, and the file is not rewritten: its
date is the first qualification's. Otherwise the record is appended after
every existing record, and the answer is `qualified`, exit 0. No record is
removed, reordered or changed, including a record for the same provider
version under another build or suite label. An absent file is an empty list
and is created, with the home directory if that is absent too.

### 3.3 Refusals

Nothing is written in any row below, and an absent file is not created.

| Case | Exit | Result |
|---|---|---|
| `STATECRAFT_RUN_ID` or `STATECRAFT_ATTEMPT` set, checked before any read | 2 | `inside-run-attempt` |
| A blocking scenario (`diverges-unreviewed` or `missing`) | 2 | `not-qualifiable`, naming the provider version and each blocking scenario |
| The capture set or corpus refused by the comparison (spec 052 R-1) | 2 | `not-comparable`, with `provider compare`'s message |
| A capture or corpus directory that cannot be read | 4 | `not-comparable` |
| The qualification lock held by another process | 2 | `qualifications-busy` |
| The file a symbolic link, unreadable, or not a list of records | 4 | `qualifications-unreadable`, naming the path |
| The write or rename failed | 4 | `not-written`; the old file is in force |
| Missing or extra operands | 3 | usage, as `provider compare` |

`not-qualifiable` is 2, not compare's 1: this verb was asked to write and
declined. The binary's reader (`adapters::records`) reads an unreadable file
as no records; this verb must not, or its rewrite would drop every record.

### 3.4 The lock and the write

The product home's writers serialise through a lock file beside what they
guard, taken with `flock` and without waiting, so a held lock is a refusal and
never a wait: the repository lock (spec 003 section 3.1.4 rule 7), the
observation lock (spec 027 section 3.8) and the loop lock (spec 083 section
3.3). Nothing in the binary wrote `qualifications.json` before this verb, so
it has no lock to share; it takes `qualifications.lock` beside the file, in
the same discipline, and holds it from before the read to after the rename.

The new list goes to a flushed temporary file in the home and is renamed over
`qualifications.json`, and the directory is flushed, as spec 002's manifest
write does: an interruption leaves the old list or the new one. The file keeps
its shape, a list of `PairedRecord`, whose snake_case keys spec 006 section 5
grandfathers.

### 3.5 What it does not establish

The record means what spec 004 sections 3.4 and 3.16 and spec 052 section
3.4 make it mean, and no more: the adapter build named in it carries the
negative suite labelled in it (spec 004 section 3.5, which that build's own
tests prove, `make verify SPEC=004`), and the provider version named in it
was compared against the goldens and found qualifiable. The verb does not run
the negative suite, does not observe that the build's tests passed, and does
not check that the compared version is the one installed; a record for a
version not installed qualifies nothing until that version is observed.

It launches no provider session, spawns no process, opens no connection and
reads no credential (spec 052 R-3). It is an operator's act and refuses
`inside-run-attempt` as spec 063 section 3.9 and spec 083 section 3.3 word
it, a check that is not a security boundary (constitution VIII). A
hand-edited record is still read, since the home stays writable by the same
user (`F-09`); the record is unsigned (`F-03`); writing the home publishes
nothing (`F-02`) and spends no provider usage (`F-06`).

### 3.6 The answer

`--json` renders the same value as the human output, with keys in spec 006's
rule and result words in kebab-case: `result`, one of `qualified`,
`already-qualified`, `not-qualifiable`, `not-comparable`,
`inside-run-attempt`, `qualifications-busy`, `qualifications-unreadable`,
`not-written`; `providerVersion`, `adapter`, `adapterVersion`,
`suiteVersion` and `date` when a record was written or found; `blocking`,
the blocking scenarios, empty unless `not-qualifiable`; and `comparison`,
`provider compare`'s value, whenever the comparison ran.

### 3.7 The amended specs

- **Spec 002 section 3.11**: `qualifications.lock` sits beside
  `qualifications.json`, with the same owner.
- **Spec 004 section 3.4**: `provider qualify` is the one verb that writes a
  record; section 3.8's rows on unqualified binaries stand.
- **Spec 006 section 3.1**: one row, section 3.1's synopsis, owned here.
- **Spec 052 section 3.4**: its refused record is this verb's
  `not-qualifiable`.

## 4. Out of scope

- Re-qualifying automatically: `loop run` neither captures nor qualifies,
  and a provider update still stops it until an operator runs this verb.
- Another adapter's comparison corpus; the Codex adapter (spec 055) brings
  its own.
- Changing what `doctor`, the posture or the attempt record report about
  qualification, and removing or expiring records.

## 5. Resolved decisions

**2026-12-04: an identical pair is not rewritten.** A duplicate would make
the file's length a count of invocations, and a replacement would move the
first qualification's date.

**2026-12-05: the lock's dependency arrives ahead of the code.** Section 3.4's
lock is the advisory `flock` the other home writers take, through `rustix`,
which the Claude Code adapter crate did not yet name. A dependency change is
a pull request of its own, so the manifest line lands first and the append
operation that uses it follows. `rustix` is already in the lockfile; no new
crate enters the tree.

## Verification

Pending implementation. Each line is one command, and each names a test the
implementing change adds.

```verify:cli
cargo test -p statecraft-adapter-claude-code --locked --lib qualification::append
cargo test -p statecraft-cli --locked --test provider_qualify a_qualifiable_comparison_appends_one_record
cargo test -p statecraft-cli --locked --test provider_qualify an_identical_pair_is_already_qualified
cargo test -p statecraft-cli --locked --test provider_qualify a_blocking_scenario_writes_nothing
cargo test -p statecraft-cli --locked --test provider_qualify inside_a_run_attempt_it_refuses
cargo test -p statecraft-cli --locked --test provider_qualify a_held_lock_refuses
cargo test -p statecraft-cli --locked --test provider_qualify a_malformed_file_is_not_rewritten
```
