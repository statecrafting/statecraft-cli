---
id: "094-run-dry-run-and-run-path-doctor"
title: "run --dry-run shows the launch a run would make and writes nothing, and doctor diagnoses the run path"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 002, 003 and 006. Today the only way to learn what a run
  would launch is to launch it: the work order, the constructed child
  environment, the per-run configuration and the admission verdicts are
  formed inside `run`, interleaved with the writes that record them, and a
  refusal is learned by spending a launch. Spec 049's dry run evaluates an
  admission policy over a hosted bundle, which is a different thing. This
  spec adds `run <id> --dry-run`: it forms what `run` would form, from the
  same library entry points, evaluates every admission step that reads,
  reports every step that would write as what it would write, and writes,
  binds and launches nothing. It also gives `doctor` a run-path section, the
  host facts a run depends on and no spec reads today in one place: the
  adapter executable and its version against the recorded qualification,
  whether the operator's provider token is present (never its value), the
  product home, a loopback bind, and the boundary self-test.
amends:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
extends:
  # The readings `run` makes under the lock, made without it and creating
  # nothing: the chain read, the journal read and the halt check over the
  # queued requests.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # `doctor`'s report carries and judges the run-path section.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # The `--dry-run` binding, its answer, and `doctor`'s run-path facts.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "006-command-surface"
  - "007-family-envelope"
  - "019-context-packet-consumption"
  - "042-per-run-provider-configuration"
  - "047-capability-seam"
  - "050-local-halt"
  - "051-host-held-provider-credentials"
  - "080-work-order-and-questions"
  - "091-provider-qualify"
obligations:
  - id: "R-1"
    kind: requirement
    text: "run <id> --dry-run forms the work order, the constructed child environment, the per-run configuration and the launch plan through the same library entry points run uses, with every flag run accepts, and answers them under the family envelope."
    anchor: "3-1-what-the-dry-run-forms"
  - id: "R-2"
    kind: requirement
    text: "Every admission step that only reads is evaluated and reported with the refusal run would give, by the same code and word; the first refusal does not stop the dry run, which reports every step it could evaluate and marks each step after a refusal that depends on it as not-evaluated."
    anchor: "3-2-admission-steps"
  - id: "R-3"
    kind: requirement
    text: "The dry run reports a value whose name is classed secret, the per-attempt token and every value the operator's store supplies, only as redacted with its length class; it never reads the operator's token value at all."
    anchor: "3-3-redaction"
  - id: "R-4"
    kind: requirement
    text: "doctor reports a run-path section: the selected adapter's executable as resolved from the constructed PATH, its reported version and whether a qualification record names that version, whether the operator's provider token is present in the store, whether the product home is writable, whether a loopback port can be bound, and the boundary self-test's verdict; each is present, absent, refused or unknown with a reason, and any finding exits 1."
    anchor: "3-5-the-run-path-section-of-doctor"
  - id: "I-1"
    kind: invariant
    text: "run --dry-run appends no record, creates no lock, workspace, worktree, branch, reference, packet, launch record or exchange directory, writes no file under the product home or the target, binds no socket, launches no provider, and spawns no process except the read-only queries run's own admission makes (the spec-spine CLI and read-only git queries) and the adapter executable's version query."
    anchor: "3-4-what-it-never-does"
  - id: "I-2"
    kind: invariant
    text: "A dry run that reports would-launch is not an admission: run decides again from scratch, and a dry run never shortens, caches or substitutes for any step of run."
    anchor: "3-4-what-it-never-does"
  - id: "V-1"
    kind: verification
    text: "On a fixture target, run --dry-run of an approved spec answers would-launch with the work order run then records, byte for byte in its digest; with an unarmed project, a live attempt and a held halt each, it answers the refusal run gives; a tree snapshot of the target and the product home before and after is identical; the operator token never appears in the answer."
    anchor: "verification"
    inputs:
      - "crates/statecraft-cli/tests/run_dry_run.rs"
      - "crates/statecraft-cli/tests/doctor_run_path.rs"
---

# 094: `run --dry-run`, and the run path in `doctor`

## 1. Purpose

A run is the most expensive act the product performs and the least
inspectable before it happens. What it would launch exists only inside
`run`: the work order (spec 080 section 3.1) is resolved under the lock, the
child environment is constructed (spec 004), the per-run configuration and
the harness are prepared (specs 002 and 047), the context manifest is
composed (spec 019), and each of those steps is interleaved with the writes
that record it. An operator who wants to know whether a run would be
admitted, or what a session would be given, learns it by launching, and a
refusal costs a launch record.

Two gaps follow, and this spec closes both. The first is per run: show the
launch without making it. The second is per host: the facts every run
depends on (the adapter is installed and qualified, the token is in the
store, the boundary works) are checked today only when a run trips over one,
one at a time.

## 2. Territory

- The `run` binding and the `doctor` binding in `crates/statecraft-cli/`
  (spec 006).
- An entry point in `crates/statecraft-run/` that resolves a work order
  without the lock and without appending (spec 003), where the current
  resolution cannot be called that way.
- `doctor`'s report in `crates/statecraft-environment/` gains the run-path
  section (spec 002 section 3.5).

The implementation pull request declares the `extends` edges for those three
units. Nothing here changes what `run` itself does.

## 3. Behavior

### 3.1 What the dry run forms

`run <id> --dry-run` accepts every flag `run` accepts (`--adapter`,
`--budget`, `--check`, `--judges`, the mode) and forms, through the entry
points `run` calls, never through a second implementation (spec 006 section
3.2):

1. **The work order**, as spec 080 section 3.1 resolves it, with its digest.
   Where the resolution reads the run's earlier attempts, it reads them; it
   never takes the repository lock to do so (section 3.4).
2. **The constructed child environment**: every variable name the child
   would receive and its value, redacted as section 3.3 says.
3. **The per-run configuration**: each file the adapter's declaration (spec
   047) would write, by its path relative to the per-run directory, with the
   digest of the content it would have. The harness's hooks are named by the
   shipped identity spec 002 records, not reprinted.
4. **The launch plan**: the adapter and its executable, the argument vector,
   whether a witness would be started and whether it is required, whether
   the gateway of spec 051 would be bound (its address is `loopback, port
   assigned at launch`), and the boundary profile by name and digest.
5. **The context manifest's composition**: which packets spec 019 would
   assemble, by kind and source path. The packets are not assembled, since
   assembling them retains them; the answer says so.

The human rendering prints these in that order. `--json` renders the same
value (spec 006 section 3.4).

### 3.2 Admission steps

Every admission step of `run` that only reads is evaluated: the project is
registered and armed, the spec is approved and ready (or the readiness
override applies, spec 003 section 3.1.4), the halt state (spec 050), a live
attempt on the repository (spec 003 section 3.7, read from the record, not
from the lock), the committed requirement's content (spec 002 section 3.25),
the work order's own refusals, ask-mode admission (spec 080 section 3.2), and
the adapter's declared capabilities against what the launch needs (spec 047).

Each is reported as `admitted`, `refused` with the code and word `run` would
give, or `not-evaluated` with the step whose refusal it depends on. The
first refusal does not end the dry run, because the operator's question is
usually "what else is wrong", and a launch answers one refusal at a time.

Steps that cannot be evaluated without writing or spawning are reported as
`deferred-to-launch`: the boundary self-test (it spawns a probe), the
startup acknowledgment (spec 002 section 3.32, which needs a session), the
witness producer's start, and the context packets' assembly.

### 3.3 Redaction

A value is printed redacted, as `redacted` with a length class (`empty`,
`short`, `long`), when its variable name is classed secret: the per-attempt
token spec 051 gives the child, any name the adapter's declaration marks as
credential-bearing, and any name ending `_TOKEN`, `_KEY`, `_SECRET` or
`_PASSWORD`. The rule is closed and stated here so that a reviewer can check
an answer against it.

The dry run never reads the operator's token from spec 042's store, so it
cannot print it: whether one is present is `doctor`'s question (section
3.5), answered without reading the value either.

### 3.4 What it never does

A dry run writes nothing and launches nothing. It appends no record to any
chain, creates no lock file (if the lock is held, that is reported as a live
attempt, as section 3.2 reads it), and creates no workspace, worktree,
branch, candidate or building reference, packet, launch record, exchange
directory or per-run directory. It binds no socket and launches no
provider. The processes it may start are the read-only queries `run`'s own
admission makes, through the same entry points (the spec-spine CLI that
answers the corpus report and the suite plan, and read-only `git` queries of
the committed project layer), and the adapter executable with the version
argument its declaration names, which `doctor` also uses (section 3.5).

A dry run that answers `would-launch` admits nothing. `run` decides again
from scratch, the world can change between the two, and no result of a dry
run is cached for, or read by, a later `run`.

### 3.5 The run-path section of `doctor`

Spec 002 section 3.5 has `doctor` report the adapters configured versus
available and absent provider prerequisites. This section makes that a named
part of its report, `runPath`, with one entry per fact:

| Fact | Present when |
|---|---|
| `adapterExecutable` | The selected adapter's executable resolves on the constructed PATH, named by its resolved path. |
| `adapterVersion` | The version query answers; the version is reported. |
| `qualification` | A qualification record (spec 091) names that adapter and version. |
| `providerToken` | Spec 042's store holds a token for the adapter's provider. Presence only: the value is never read into the process. |
| `productHome` | The product home exists and a file can be created and removed in it. |
| `loopbackBind` | A socket binds `127.0.0.1:0` and is closed at once. |
| `boundarySelfTest` | The boundary self-test of spec 004 passes for the selected adapter's profile. |

Each is `present`, `absent`, `refused` (with the reason the check gave) or
`unknown` (with why it could not be checked; unknown is never reported as
present). `doctor` stays read-only in the sense of section 3.5 of spec 002:
the bind, the home probe and the self-test leave nothing behind, and none of
them repairs anything. Any fact other than `present` is a finding and exits
1, as every other `doctor` finding does.

## 4. Out of scope

- Naming the process that holds a port. That is spec 096's census, which
  adds a holder to the `loopbackBind` fact and to a launch's bind refusal.
- `loop run --dry-run`. The loop's next step depends on records a dry run
  does not write, so a loop dry run is one `run --dry-run` of the spec the
  loop would pick; a verb for that follows if it is wanted.
- Comparing the installed binary with the source it was built from. The
  binary reports its own version; no pin of the product's own binary exists
  to compare it with.

## 5. Resolved decisions

**2026-12-04: a flag on `run`, not a `plan` verb.** The run id is the spec
id, and spec 006 already reserves words after `run`. A flag keeps every
`run` argument meaning the same thing in both, which a separate verb would
have to restate.

**2026-12-04: report every step, not the first refusal.** `run` stops at the
first refusal because it must not act past one. A dry run acts on nothing,
so stopping early would only hide the second problem until the next attempt.

**2026-12-04: the self-test is `doctor`'s, not the dry run's.** It spawns a
probe under the boundary, and the dry run's promise is that it starts
nothing but a version query and the read-only queries `run` makes. The self-test does not depend on the spec
being run, so it belongs with the host facts.

**2026-12-04: prior art.** NVIDIA NeMo Relay's `run --dry-run --print` and
`doctor --json` show the configuration a wrapped agent would receive and
diagnose the host; this spec takes the idea, not its shape.

**2026-12-05: the dry run may make the read-only queries `run` makes.**
The build found I-1 as first written in conflict with R-2 and section 3.1.
I-1 allowed no process but the adapter's version query, while R-2 has the
dry run evaluate readiness, the coverage plan, the work order's declared
checks and the ask paths, and section 3.1 forbids a second implementation of
them; `run` answers each through the spec-spine CLI or a read-only `git`
query. I-1 and section 3.4 now admit those read-only queries, made through
`run`'s own entry points, and still forbid any write, any bind and any
provider launch. Decided under the owner's delegation.

**2026-12-05: the dry run's own exit.** The spec names each step's code
and word, not the verb's. A `would-launch` answer exits 0 and a
`would-refuse` answer exits 1, a finding, under `report`: the dry run
itself was not refused. The first refusal in `run`'s order is repeated as
`refusal`, with `run`'s exit code, `error.kind`, message and details.

**2026-12-05: `--rework` and `--dry-run`.** Spec 082 section 3.8 has
`--rework` take no other flag, and `--dry-run` is a flag, so the two
together are usage, as any other flag beside `--rework` already is.

**2026-12-05: what is formed at the launch.** A value the launch assigns
from the attempt's own paths, ports or minted token (the boundary's
temporary area, the Git roots, the gateway's address and token, a managed
session's settings document and the compiled boundary profile's digest) is
named and marked as assigned at the launch, never invented. A secret's
length class is `empty` at 0 bytes, `short` up to 16 and `long` beyond.

**2026-12-05: a failed self-test is a fact, not a refused `doctor`.**
`doctor` used to refuse whole when its confined version observation could
not be admitted. The run-path section reports that as `boundarySelfTest`
`refused`, with the adapter's version and qualification `unknown`, and
exits 1. The self-test is the one the confined version observation runs,
made whether or not an executable resolves.

**2026-12-30: an asking run without a gate is refused where both look.** A
project with an environment and no harness requirement registers no admission
gate, so a run that asks questions cannot be held. `run` refused it only at the
launch, after it had made a workspace and recorded the attempt, and the dry run
answered `would-launch`. Both now decide it at the ask admission step of
section 3.1, from the manifest: `work-order-refused` naming `mode`, exit 2, as
for a project with no environment. Nothing is prepared or recorded by then. The
launch keeps its own refusal behind it. No question of spec 080 changes: such a
run was refused before.

**2026-12-31: a spending limit and the account are steps too.** `run` refuses a
limit it could not count (spec 095 section 3.5) and an order no provider account
holds (spec 168 section 3.3) before its intent, and the dry run answered
`would-launch`. Both only read, so section 3.2 asks for them: `spendLimits` and
`providerAccount` call what `run` calls. Placement reads no credential.
`providerCredential`, which does, is `deferred-to-launch`. So is
`providerAccount` in a home with no account and no token: section 3.3 leaves
whether a token is present to `doctor`, so the dry run neither refuses for it
nor says that an account was found.

## Verification

Each line is one command. The test files are written by the implementation.

```verify:cli
cargo test -p statecraft-cli --test run_dry_run
cargo test -p statecraft-cli --test doctor_run_path
```
