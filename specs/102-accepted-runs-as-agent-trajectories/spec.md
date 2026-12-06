---
id: "102-accepted-runs-as-agent-trajectories"
title: "An accepted attempt is exported as an ATIF agent trajectory, from its records and its retained provider stream, to a file the operator names"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 002, 003, 004 and 006. An attempt's record says how it ended
  and what was accepted, but not what the agent did turn by turn, and the
  provider's event stream is read during supervision and not kept. This spec
  retains each attempt's stream as a write-once launch record, and adds
  `run export --trajectory`, which writes one attempt as an Agent Trajectory
  Interchange Format (ATIF) document, the format of Harbor's RFC 0001 that
  NeMo Relay also emits. Only an attempt whose acceptance passed is exported
  by default; others need a flag and are marked. Known secret values and
  paths outside the workspace are redacted, the same inputs give the same
  bytes, and the file is written only where the operator names.
amends:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "006-command-surface"
extends:
  # `stream.jsonl` and `prompt.txt` among an attempt's launch records.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The `provider-stream` evidence record.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The supervisor keeps the bytes it read; the step type, the ATIF writer,
  # redaction and canonical encoding.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # Mapping Claude Code's stream to steps.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The Codex mapping carries the kept bytes through; it maps no stream yet.
  - { spec: "055-codex-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-codex/" }, nature: additive }
  # Listing every held hosted credential, whose tokens an export redacts.
  - { spec: "038-hosted-client", unit: { kind: directory, path: "crates/statecraft-hosted/" }, nature: additive }
  # `run export --trajectory`, and retention in the launch path.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "015-managed-session-evidence"
  - "042-per-run-provider-configuration"
  - "046-secret-type"
  - "082-judges-and-decision"
obligations:
  - id: "R-1"
    kind: requirement
    text: "When the supervisor ends an attempt it writes the attempt's provider stream verbatim, as read, to stream.jsonl in the attempt's launch-record directory with no-replace, and appends a provider-stream evidence record naming its length and sha256 digest; a stream that cannot be written is recorded as not-retained with the reason and never changes the outcome."
    anchor: "3-2-the-retained-stream"
  - id: "R-2"
    kind: requirement
    text: "run export --trajectory exports one attempt whose acceptance record holds a receipt; an attempt without one is refused unless --include-unaccepted is given, and then the document records the acceptance word and reason and any held decision; an attempt with no retained stream, or whose stream no longer matches its recorded digest, is refused naming which."
    anchor: "3-3-what-is-exportable"
  - id: "R-3"
    kind: requirement
    text: "Before writing, every occurrence of a known secret value is replaced by a marker naming the secret, and every absolute path is rewritten relative to the workspace or replaced by a fixed marker; the operator's provider token and the per-attempt token are among the known values whenever the process can obtain them, and the document names the secret names applied, never a value."
    anchor: "3-5-redaction"
  - id: "R-4"
    kind: requirement
    text: "The same records, the same retained stream and the same set of known secret names produce byte-identical output: keys sorted, no insignificant whitespace, one trailing newline, and no value taken from the clock, the host or the environment at export time."
    anchor: "3-6-determinism"
  - id: "R-5"
    kind: requirement
    text: "The export writes only to the path --out names, creating it with no-replace and refusing a path that exists, a path inside the run's workspace, or a missing parent; it writes nothing else and appends nothing to the run record."
    anchor: "3-7-where-it-is-written"
  - id: "V-1"
    kind: verification
    text: "From a recorded Claude Code stream fixture: an accepted attempt exports a document that the reference ATIF validator accepts; exporting it twice gives identical bytes; a fixture line holding a known secret value and an absolute path outside the workspace exports neither; an unaccepted attempt is refused without the flag and marked with it; an existing --out path is refused and left unchanged."
    anchor: "3-6-determinism"
    inputs:
      - "crates/statecraft-adapter-claude-code/testdata/stream/"
      - "crates/statecraft-cli/src/launch.rs"
---

# 102: Accepted runs exported as standard agent trajectories

## 1. Purpose

An attempt that passed acceptance is a worked example: a task, the turns an
agent took, the tools it called, and an independent judgment that the result
held. Evaluation and training tooling reads such examples as trajectories,
and several tools now share one format for them.

That format is the **Agent Trajectory Interchange Format (ATIF)**, specified
by Harbor's RFC 0001 (`harbor-framework/harbor`,
`rfcs/0001-trajectory-format.md`, Apache-2.0), whose reference
implementation is a set of Pydantic models and a validator in the same
repository. NVIDIA NeMo Relay's ATIF exporter writes ATIF v1.7. The RFC's
current version is v1.8, which adds only audio content parts.

This product cannot produce one today: as measured on 2026-12-04, the launch
path decodes the provider's stream during supervision and keeps only what it
derives (refusals, delivery observations, hook responses, the session id,
version and model), not the turns. So this spec does two things: it keeps
the stream, and it exports from it.

## 2. Territory

- `crates/statecraft-home/` (spec 002): the stream's place among the launch
  records of spec 002 section 3.37.
- `crates/statecraft-run/` (spec 003): the `provider-stream` evidence record.
- `crates/statecraft-adapter/` (spec 004): a provider-neutral step type, the
  ATIF writer, redaction and canonical encoding. No provider name, as that
  crate's rule requires.
- `crates/statecraft-adapter-claude-code/` (spec 004): mapping Claude Code's
  stream to steps. The Codex adapter (spec 055) maps its stream in a later
  change; until then its attempts refuse export `mapping-unavailable`.
- `crates/statecraft-cli/` (spec 006): the verb, and writing the stream in
  the launch path.

The implementation pull request declares the `extends` edges for these
units: a draft that carries them would make the gate refuse every change to
those crates until ratification.

## 3. Behavior

### 3.1 The target format

The export writes `schema_version: "ATIF-v1.7"` as RFC 0001 defines it at
Harbor commit `0533a59c41ce435d9e59ff8c82da67f6e5b6edc7`, the commit that
made v1.7 current. v1.7 is chosen because it is what NeMo Relay emits and
because v1.8's only addition, audio, never occurs here. A move to a later
version is its own change. Sections 3.2 to 3.7 hold for any target format;
only section 3.4 is ATIF's.

### 3.2 The retained stream

When the supervisor ends an attempt that spawned a provider process, the
launch path writes every line the supervisor read from the child's standard
output, in order and byte for byte, to

```
<home>/records/<key>.startup/<run>/<attempt>/stream.jsonl
```

beside spec 015's `intent.json` and `record.json`, created with no-replace,
and then appends an evidence record, subject `provider-stream`, naming the
file's length and sha256 digest. Lines the supervisor drained and did not
decode (spec 004's oversized line, output after the terminal event) are
written as read and counted in the record. The directory is inside the
product home, which the child cannot reach under spec 004 section 3.18.

A write that fails is recorded as `provider-stream` with `not-retained` and
the reason. Retention is evidence: it never changes the outcome, the
candidate or acceptance. An attempt that spawned nothing has no stream and no
record.

The stream holds whatever the session saw, including file contents and tool
output. It stays in the operator's own home, under the same custody as the
launch records, and leaves it only through section 3.3's verb.

### 3.3 What is exportable

```
run export --trajectory <path> <run-id> --attempt <n> --out <file> [--include-unaccepted]
```

By default only an attempt whose acceptance record (spec 005) holds a
receipt is exported. Without `--include-unaccepted`, any other attempt is
refused exit 2 with the acceptance word and reason. With it, a failed,
refused, interrupted or cancelled attempt is exported and marked, and so is a
completed attempt whose acceptance did not pass; a held decision (spec 082
section 3.6) is recorded in the document either way.

Refusals, each exit 2 naming the reason: `stream-not-retained` (no
`provider-stream` record, which every attempt before this spec lacks),
`stream-changed` (the file's digest differs from the record),
`mapping-unavailable` (the attempt's adapter maps no stream), and a stream the
mapping cannot read, naming the line number.

### 3.4 The ATIF document

| ATIF field | Source |
|---|---|
| `schema_version` | `ATIF-v1.7` |
| `session_id` | the run id |
| `trajectory_id` | the attempt intent's `record_hash` |
| `agent.name`, `agent.version` | the adapter's name and the provider version its stream reported (spec 015) |
| `agent.model_name` | `providerSession.model` from the attempt record, where present |
| `steps` | the adapter's mapping of the retained stream, numbered from 1 |
| `final_metrics` | the provider's reported totals, where its stream reports them; a value it does not report is omitted, never 0 |
| `extra.statecraft` | run id, attempt number, spec id, work order digest, candidate commit, acceptance word and receipt identity, decision word, the trace id of spec 097 where one is recorded, the stream's digest, and the redaction names of section 3.5 |

The first step is `source: "user"` carrying the prompt the attempt was
given. Where that prompt is held is open: the supervisor writes it to the
child's standard input and no record found on 2026-12-04 keeps it, so the
implementation either retains it beside the stream, under section 3.2's
rule, or the spec is amended before it is built. Each provider turn is a
`source: "agent"` step: its text as `message`, each tool call as a
`tool_calls` entry with the provider's call id, and the matching tool results
as that step's `observation.results` with `source_call_id`. Where the stream
does not give per-call boundaries the step sets `llm_call_count` as the RFC
requires. A denied tool call (spec 004 section 3.11) is an observation result
whose `extra.statecraft.denied` is true.

Judge sessions are not in the attempt's trajectory (section 4).

### 3.5 Redaction

Redaction is by known value and by path. It does not detect secrets it was
not told about: a credential the session read from a file and printed is
exported unless its value is known. That residual is stated in the verb's
output on every export.

1. **Known values.** The process collects every secret value it can obtain:
   the operator's provider token from spec 042's store, every secret in spec
   046's store, and the attempt's per-attempt token where it is still
   retrievable. Every occurrence of each, in any string, is replaced by
   `[redacted:<name>]`. A value shorter than 8 bytes is not used, because it
   would redact ordinary text; its name is listed as `skipped`.
2. **Paths.** An absolute path under the run's workspace becomes relative to
   it, prefixed `./`. Any other absolute path becomes `[outside-workspace]`,
   except the product home, which becomes `[home]`. Paths are recognised as
   the platform's absolute form at a word boundary.
3. **Environment.** No environment variable's value is copied by the
   mapping. A value that appears in tool output is subject to rules 1 and 2
   only.

`extra.statecraft.redaction` lists the names applied and skipped and the
count of path rewrites, never a value.

### 3.6 Determinism

The output is a pure function of the run record, the retained stream and the
set of known secret names and values. Keys are sorted, there is no
insignificant whitespace, and the file ends with one newline. Timestamps come
from the stream or the records, never from the clock at export; no host
name, user name or export time is written. Exporting the same attempt twice
with the same secret store gives the same bytes.

### 3.7 Where it is written

Only to `--out`. The file is created with no-replace; a path that exists, a
path inside the run's workspace, or a missing parent directory is refused
exit 2 and nothing is written. There is no default path and no standard
output form. The export appends nothing to the run record and changes no
state: it is a read, and the file is the operator's.

## 4. Out of scope

- Judge sessions as trajectories, or as ATIF subagent trajectories.
- A whole run, or several attempts, in one document.
- Uploading a trajectory anywhere.
- Detecting secrets by pattern.
- The Codex stream mapping (a later change under spec 055).
- Deleting or expiring retained streams.

## Verification

V-1 runs through the built binary: an attempt whose fixture provider replays
a recorded Claude Code stream is launched, retained, accepted by the product
and exported. The reference validator is a Python package no check runner
has, so each document is checked against its rules by
`statecraft_adapter::trajectory::check`; with `STATECRAFT_ATIF_EVIDENCE` set
to a directory the suite keeps every document it exported, for the reference
validator to be run over the same bytes.

```verify:cli
cargo test -p statecraft-adapter --locked --lib trajectory::
cargo test -p statecraft-adapter --locked --lib supervisor::tests::r1_
cargo test -p statecraft-adapter-claude-code --locked --lib trajectory::
cargo test -p statecraft-run --locked --lib stream::
cargo test -p statecraft-home --locked --lib r1_
cargo test -p statecraft-hosted --locked --test hosted held_
cargo test -p statecraft-cli --locked --lib trajectory::
cargo test -p statecraft-cli --locked --lib r1_
cargo test -p statecraft-cli --locked --test run_startup r1_
cargo test -p statecraft-cli --locked --test trajectory_export
```

## 5. Resolved decisions

**2026-12-04: ATIF, as Harbor's RFC 0001 defines it.** It is a public RFC
with a reference validator, and it is what NeMo Relay emits. Version v1.7,
pinned to the commit that made it current.

**2026-12-04: retain the stream.** A trajectory built from the records alone
would have no turns; the stream is the only source for them.

**2026-12-04: accepted only, by default.** An accepted attempt is the case
the operator asked for; an unaccepted one is still useful as a negative
example, so it is exportable when asked for and is marked.

**2026-12-04: redaction by known value.** Pattern detection would be a
guess presented as a guarantee; known values are exact, and the residual is
stated.

**2026-12-06: the prompt is retained beside the stream.** Section 3.4 left
open where step 1's prompt is held. The launch path writes the bytes it gave
the provider's standard input to `prompt.txt` in the same directory, under
section 3.2's rule, and the `provider-stream` record names its length and
digest beside the stream's; an export refuses `stream-changed` for either.

**2026-12-06: how a stream is kept.** Both files are written once as the
launch records are (a temporary file renamed with no-replace) and created
`0600`, because the stream holds file contents and tool output. A stream over
128 MiB is not kept at all and is recorded `not-retained`: a prefix is not the
stream verbatim. A supervision that fails after the spawn loses the stream
with it and is recorded `not-retained` too.

**2026-12-06: which secrets an export can obtain.** The provider token from
its configured backend (the file is read, or the helper is run, as a launch
does); the access and refresh tokens of every hosted credential, which are
the other values held as spec 046's type; and not the per-attempt token,
which lives only in its gateway and the per-run directory removed with it.
A value that cannot be obtained is listed `unobtainable` in
`extra.statecraft.redaction`, never silently left out.

**2026-12-06: the verb's other words.** Refusals, exit 2: `not-accepted`,
`no-such-attempt`, `stream-unreadable` (naming the line, or a stream that
reports no provider version, since `agent.version` is required and is never
invented), `out-exists`, `out-in-workspace`, `out-parent-missing`. The file
is created `0600`. A provider message is one step with `llm_call_count` 1; a
subagent's step names its parent call in `extra.statecraft.parentCallId`.
