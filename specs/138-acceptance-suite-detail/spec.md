---
id: "138-acceptance-suite-detail"
title: "The acceptance record names each suite check, and a check that did not pass keeps a bounded tail of its output on the host"
status: approved
implementation: in-progress
created: "2026-12-10"
summary: >
  Amends specs 005, 082 and 107. accept runs every Verification command of
  the spec and keeps, of all of it, one word: suite-did-not-pass. Which
  command failed, with what exit code, and what it printed are thrown away,
  so a person reading a not-accepted run has to run the suite again by hand
  to learn why. The acceptance record now carries one entry per suite check:
  the command, its state, its exit code and, for a check that did not pass,
  the size and digest of a bounded tail of each output stream. The tail
  bytes stay in a file on the host and are never part of the run record.
  The declared delivery check gains the same output member. review show
  passes the entries through and prints the first check that did not pass.
amends:
  - "005-acceptance-and-evidence"
  - "082-judges-and-decision"
  - "107-accept-runs-delivery-check"
depends_on:
  - "003-work-and-run-semantics"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "082-judges-and-decision"
  - "107-accept-runs-delivery-check"
extends:
  # The `suite` member of the acceptance record, the `output` member of an
  # entry and of the delivery check, the tail and its bound, and the
  # directory the tail files of an attempt live in.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # A check keeps the tails of its output when it ran to an exit and did not
  # pass, and reads as the entry the record names.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-acceptance/" }, nature: additive }
  # `accept` writes the tail files and fills the members; `review show`
  # prints the first check that did not pass and takes `--output`.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "The acceptance record of spec 082 section 3.5 carries suite whenever accept ran or tried to run the spec's Verification commands: one entry per check in the order of the plan read at the base, each with command, state (passed, failed or unknown), exitCode when the command ran to an exit, and reason when the state is unknown. A record without the member reads suite not-recorded and never as a suite that passed."
    anchor: "3-1-the-suite-member"
  - id: "R-2"
    kind: requirement
    text: "An entry whose check ran and did not pass carries output with stdout and stderr, each holding bytes (the stream's whole length), kept (the length of the tail kept, at most 16384) and sha256 of the kept bytes; the kept bytes are the last kept bytes of the stream, written to a file under the product home beside the repository's chain before the record is appended. A check that passed carries no output."
    anchor: "3-2-the-output-tail"
  - id: "R-3"
    kind: requirement
    text: "The deliveryCheck member of spec 107 section 3.4 carries the same output member when the declared check ran and did not pass, and its tail files are written by the same rule."
    anchor: "3-3-the-delivery-check"
  - id: "R-4"
    kind: requirement
    text: "review show --json carries suite under acceptance as recorded; its human output, and accept's for a failed acceptance, print one line for the first entry that did not pass (its position, command, state and exit code) and the paths of its tail files when they exist. Neither verb prints tail bytes unless --output is given, and then prints only bytes whose digest matches the record; an operand that names no entry or an entry with no output is refused, exit 2, and a tail that is missing or does not match is exit 1."
    anchor: "3-4-what-is-shown"
  - id: "I-1"
    kind: invariant
    text: "No tail byte is written into the run record, a receipt or any artifact a verb submits; the acceptance word, its reason, the receipt, every exit code of accept and review show's next and nextReason are what they were before this spec; a tail file that is missing or whose bytes do not match the recorded digest is reported as such and never printed as the check's output."
    anchor: "3-5-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "A suite of three commands whose second fails is recorded as three entries in order, the second failed with its exit code and an output member, the others passed without one; a stream longer than the bound keeps its last 16384 bytes and records the whole length; a stream within the bound is kept whole; a command that outlives the deadline is unknown with its reason and no output; the record serializes no tail byte; a record written before this spec reads not-recorded; a tail file altered after the record was written is reported as not matching and is not printed."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/review.rs"
      - "crates/statecraft-acceptance/src/independence.rs"
      - "crates/statecraft-cli/src/accept.rs"
      - "crates/statecraft-cli/src/decision.rs"
---

# 138: The acceptance record names each suite check, and a check that did not pass keeps a bounded tail of its output on the host

## 1. Purpose

`accept` reads the spec's Verification commands at the base, runs each one
under the confinement of spec 005 section 3.19, and forms a `Check` for each:
the command, its exit code and its state. Then `mint` folds them into one
reason, `suite-did-not-pass`, with a count of the checks that did not run,
and the acceptance record of spec 082 section 3.5 keeps that word and
nothing else of the suite.

The third unattended loop run (spec 131, 2026-12-08) ended `not-accepted`,
`suite-did-not-pass`. Finding which of three commands had failed, and that
six of its tests could not launch the product inside the confinement, took a
scratch debug build and a rerun by hand. The loop of spec 083 stops on this
answer and hands the run to a person; the record should tell that person
what happened.

Spec 107 section 4 left "capturing its output in the record" out of scope
for the delivery check. This spec takes it up for both, and keeps the output
out of the record: it is repository content, and the run record is what
spec 123 submits.

## 2. Territory

No file is claimed. The record's members are `crates/statecraft-run/`
(spec 003's), where the acceptance record and `DeliveryCheck` live. `accept`
and `review show`, in `crates/statecraft-cli/` (spec 006's), write the tail
files, fill the members and print them. `crates/statecraft-acceptance/`
(spec 005's) already forms each check and is changed only if the tail
bound is placed there. The implementing change declares the additive
`extends` edges; a draft declares none.

## 3. Behavior

### 3.1 The `suite` member

The acceptance record gains `suite`, a list with one entry per check, in the
order of the plan `accept` read at the base:

| Member | Holds |
|---|---|
| `command` | The command as the plan gave it. |
| `state` | `passed`, `failed` or `unknown`, the words of spec 005 section 3.2. |
| `exitCode` | The exit code, when the command ran to an exit. |
| `reason` | Why the check did not run to an answer, when `state` is `unknown`. |
| `output` | Section 3.2, when the check ran to an exit and did not pass. |

A check that the structured report fails with an exit code of zero (spec
005 section 3.10) is `failed` with `exitCode` 0, as `Check` already reads
it. The synthetic check `accept` adds when fewer commands ran than the plan
holds is an entry like any other, `unknown` with its reason.

The member is present whenever `accept` reached the suite: every command of
the plan was run or was recorded as not run. It is absent when the
acceptance was decided before the suite (a refusal, an authority change
found first, a revision judged by spec 131's checks in place of the suite),
and in every record written before this spec. Absent reads `not-recorded`.
It is never read as an empty suite or as one that passed.

### 3.2 The output tail

For a check that ran to an exit and did not pass, `accept` keeps the end of
each of its two output streams:

| Member of `output.stdout` and `output.stderr` | Holds |
|---|---|
| `bytes` | The whole length of the stream, in bytes. |
| `kept` | The length of the tail kept: `bytes` when that is at most 16384, otherwise 16384. |
| `sha256` | The SHA-256 of the kept bytes, lower-case hexadecimal. |

The kept bytes are the last `kept` bytes of the stream exactly as the
process wrote them: no decoding, no redaction, no trimming to a line or a
character boundary. They are written to

```
<product home>/records/<repository key>.acceptance-output/<run id>/<attempt>/<n>.stdout
<product home>/records/<repository key>.acceptance-output/<run id>/<attempt>/<n>.stderr
```

where `<repository key>` is the key the chain file is named with (spec 003
section 3.3) and `<n>` is the entry's 1-based position in `suite`. A stream
of zero bytes writes an empty file and records `kept` 0 with the digest of
the empty string. The files are written, and flushed, before the acceptance
record is appended; a file that cannot be written is an `accept` failure of
exit 4 with nothing appended, because a record naming bytes that were never
kept would be a false statement about the host.

A later `accept` of the same attempt replaces that attempt's files. The
record of the earlier acceptance then names digests the files no longer
match, which section 3.4 reports and does not hide.

A check that passed keeps nothing: its entry has no `output`. A check that
did not run to an exit (the deadline, a surviving process) keeps nothing
either: its streams are incomplete and its `reason` already says why.

### 3.3 The delivery check

`deliveryCheck` (spec 107 section 3.4) gains the same `output` member under
the same rule, when the declared check ran to an exit and its state is
`failed`. Its files are named `delivery-check.stdout` and
`delivery-check.stderr` in the attempt's directory of section 3.2.

### 3.4 What is shown

`review show --json` returns the record, so it carries `suite` and
`deliveryCheck.output` as recorded. A record without `suite` is shown with
`"suite": "not-recorded"`.

The human output of `review show`, and of `accept` when the acceptance is
`failed` with `suite-did-not-pass` or `delivery-check-did-not-pass`, gains
one line for the first entry that did not pass:

```
Suite: 2 of 3 did not pass: `cargo test -p x --locked` failed, exit 101
  stdout tail: <path> (16384 of 48211 bytes)
  stderr tail: <path> (912 of 912 bytes)
```

A path is printed only when its file exists and the SHA-256 of its bytes
equals the recorded `sha256`. Otherwise the line reads `tail missing` or
`tail does not match the record` in its place.

`review show <run> --output <n>` prints the two tails of entry `<n>` (or of
the delivery check, for `--output delivery-check`), stdout then stderr, each
under a one-line heading, and only bytes that match the record. With
`--json` it prints nothing more than the record: tail bytes are never put
in a JSON answer. An unknown `<n>` and an entry with no `output` are refused, exit 2, with
the reasons `no-such-entry` and `no-output`: the operand names nothing to
print. A tail that is missing or does not match the record is exit 1, a
finding about the host, naming which.

### 3.5 What does not change

The acceptance word and its reason, `mint`'s order of checks, the receipt
and its format, the exit codes of `accept`, and `review show`'s `next` and
`nextReason` are unchanged; the policy of spec 082 reads nothing this spec
adds. The suite still runs every command of the plan, whatever an earlier
one did.

No tail byte enters the run record, a receipt, a judge's input or any
artifact a verb submits. Spec 123 submits record lines and a chain segment;
the files of section 3.2 are neither, and no verb reads them except `review
show`. Commands are already in the base's committed `spec.md`, so recording
them adds no repository content the record did not already name.

The files sit under the product home, which the protected set of spec 004
section 3.18 already withholds from a supervised process.

## 4. Out of scope

- The nested boundary: a suite command that launches the product still
  fails under the confinement on macOS. This spec makes that failure
  readable; it does not make it pass.
- Output of a check that passed, and a whole transcript of any check.
- Showing a tail to a judge, to the hub or to a phone. Each would move
  repository content off the host and needs its own decision.
- Removing tail files. They follow whatever retention the product home's
  records are given; none is specified today.
- The refusals of `accept` (exit 2), which append no record.
- Redaction. The tail is exact bytes on the operator's own host, read by
  the operator; a redacting reader would have to be specified with the
  secret type of spec 046.

## 5. Resolved decisions

**2026-12-10: digests in the record, bytes on the host.** The run record is
complete evidence and is what spec 123 submits as exact line bytes. Test
output is repository content of unbounded shape. The record therefore says
that a tail exists, how long the stream was and what the kept bytes hash to,
and the bytes stay where the suite ran.

**2026-12-10: the tail, 16384 bytes, per stream.** A failing test runner
states its verdict last, and a compiler states its first error early on
stderr and its count last; the end of each stream is the part a person
reads first. Two streams are kept apart because a test binary reports on
stdout and the build that precedes it on stderr.

**2026-12-10: every check is named, not only the failed one.** Three
entries that say passed, failed, passed tell a reader the suite ran whole;
one entry would leave that to inference.

**2026-12-10: Verification names library tests only.** A test that launches
`accept` cannot pass as a suite command under `accept`'s own confinement
(section 4), and this spec is meant to be built by `loop run`. The command
surface is still covered by the repository's own `code` job, where the
implementing change adds a `review_decision` case; that case is not listed
below.

**2026-12-10 (owner's decision): the bound is 16384 bytes per stream, fixed.**
Former section 6 item 1. The owner took the recommendation: a
repository-chosen bound would be one more committed value to validate, and a
person who needs more reruns the command.

**2026-12-10 (owner's decision): the delivery check is included.** Former
section 6 item 2. The owner took the recommendation, as section 3.3 has it: it
is the slower check and the one whose failure is hardest to reproduce by hand.

**2026-12-10 (owner's decision): `accept` prints no tail bytes.** Former
section 6 item 3. The owner took the recommendation: `accept` prints the
paths, and `review show --output` prints bytes on request, so an unattended
log holds no repository content by default.

**2026-12-10 (owner's decision): tail files are left in place.** Former
section 6 item 4. The owner took the recommendation: they stay until the
product home's records gain a retention rule, and removal is specified there.

**2026-12-10: choices of the implementing change.** The design was silent on
each; none changes a requirement.

- The implementation is the candidate of `loop run` invocation
  `loop-1796950738-40114` (run `138-acceptance-suite-detail`, attempt 2,
  after one rework). Its delivery stopped at `delivery-failed`, because the
  candidate declared no `extends` edge and the coupling gate refused it. A
  person reviewed the candidate and shipped it by hand with the three edges
  above, this entry and the `review_decision` cases section 5 names; the
  candidate's code is otherwise unchanged.
- The bound and the tail types live in `crates/statecraft-run/` beside the
  record, and `crates/statecraft-acceptance/` only attaches them to a check.
  The tail bytes are held in a member that has no serialization, so no code
  path can write one into a record.
- An entry's `state` uses the three words the delivery check already
  serializes (`passed`, `failed`, `unknown`).
- `accept` removes the attempt's directory of tail files before it writes
  the new ones, so a later acceptance that keeps nothing leaves none behind.
- `review show --output` with `--json` answers exactly as `review show
  --json` does, exit code included, when the tails match the record. A tail
  that is missing or does not match is exit 1 in either form, with the
  reason `tail-unreadable`.
- An operand that is not a positive number and not `delivery-check` names
  no entry and is refused `no-such-entry`, as is `delivery-check` when the
  record holds no delivery check.
- A revision judged by spec 131's checks records no `suite`, as section 3.1
  has it.

## 6. Open for the owner

1. **The bound.** Closed by the owner on 2026-12-10 (section 5): 16384 bytes
   per stream, fixed. Kept as a numbered entry so later references stay
   stable.
2. **Whether the delivery check is included.** Closed by the owner on
   2026-12-10 (section 5): the delivery check is included. Kept as a numbered
   entry so later references stay stable.
3. **Whether `accept` prints tail bytes itself.** Closed by the owner on
   2026-12-10 (section 5): `accept` prints the paths and no tail bytes. Kept
   as a numbered entry so later references stay stable.
4. **Retention of the tail files.** Closed by the owner on 2026-12-10 (section
   5): tail files are left in place for now. Kept as a numbered entry so later
   references stay stable.

## Verification

Each line is one command; the tests are written by the implementation.

```verify:cli
cargo test -p statecraft-run --locked --lib suite_detail_
cargo test -p statecraft-acceptance --locked --lib suite_detail_
cargo test -p statecraft-cli --locked --lib suite_detail_
```
