---
id: "097-records-as-opentelemetry-spans"
title: "Run and loop records are projected as OpenTelemetry spans under one propagated trace context, and the projection is never read back"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 002, 003, 004, 006, 080 and 083. The run and loop records are
  hash-chained and are the authority on what happened; nothing outside the
  product can watch them. This spec adds an opt-in, one-way projection: where
  the operator configures an OTLP endpoint in the product home, each loop
  iteration, run, attempt, judge session and land stage is exported as a span
  over OTLP/HTTP, with gen_ai semantic-convention attributes where they apply
  and statecraft attributes that name the record each span was projected
  from. The supervisor gives the child a W3C TRACEPARENT so a provider that
  honors it can continue the trace, and a caller's TRACEPARENT is continued.
  Export is lossy, carries no prompt, content, path or secret, and never
  fails or changes a run. An operator may attach session metadata at run or
  loop run, recorded in the work order and copied to the spans.
amends:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "006-command-surface"
  - "080-work-order-and-questions"
  - "083-loop-driver"
# The dependency lines the implementation changes, each named here beside the
# change that makes it (spec 044 section 3.3 as spec 072 reads it):
# "crates/statecraft-trace/Cargo.toml" takes getrandom, serde, serde_json,
# statecraft-secret and ureq at the versions the lockfile already holds;
# "crates/statecraft-run/Cargo.toml", "crates/statecraft-cli/Cargo.toml" and
# "crates/statecraft-home/Cargo.toml" take the trace crate by path;
# "Cargo.lock" gains those edges and no package.
# The crate this spec owns (section 2), claimed by the change that writes it.
establishes:
  - { kind: directory, path: "crates/statecraft-trace/" }
extends:
  # The `telemetry` member of home.json.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The project declaration keeps a `telemetry` member so that it can be
  # refused naming the layer.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # `traceContext` beside the work order, and `sessionMetadata` in it.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # `--session-metadata`, and the export after a verb.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "006-command-surface"
  - "046-secret-type"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
  - "083-loop-driver"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Spans are exported only when the operator's home.json names an OTLP endpoint; with none configured nothing is sent, no trace context is placed in a child's environment unless a caller supplied one, and every record is byte-identical to what it would be without this spec except traceContext."
    anchor: "3-1-opt-in-in-the-operator-layer"
  - id: "R-2"
    kind: requirement
    text: "Each span is computed from committed records only: its ids, times and attributes are a pure function of the chain, so projecting the same records twice yields the same spans; the product never reads a span, an export result or the endpoint's answer back into any record or decision."
    anchor: "3-2-the-projection"
  - id: "R-3"
    kind: requirement
    text: "A span carries only the attributes section 3.4 lists, each copied from a named record field or the work order; no prompt, event or message content, tool input or output, file content, diff, path, commit message, question or answer text, free-text reason, environment value, credential or token is exported."
    anchor: "3-5-what-is-never-exported"
  - id: "R-4"
    kind: requirement
    text: "When a trace context is in effect the supervisor sets TRACEPARENT in the constructed child environment to the attempt span's context, and TRACESTATE to the caller's when one was supplied; a loop iteration, its run, the run's attempts, judge sessions and land stage share one trace id."
    anchor: "3-6-trace-context"
  - id: "R-5"
    kind: requirement
    text: "run and loop run accept --session-metadata key=value, repeatable; the pairs are validated, recorded as the work order member sessionMetadata under spec 080's write-once rule, and copied to every span of the run as statecraft.session.metadata.<key>."
    anchor: "3-7-session-metadata"
  - id: "I-1"
    kind: invariant
    text: "An export that fails, times out or is refused never changes an exit code, an outcome, a record or a stop word; it is reported on standard error and nowhere else."
    anchor: "3-8-export-failure"
  - id: "V-1"
    kind: verification
    text: "Against a local OTLP/HTTP receiver, a loop iteration that runs one attempt exports loop, run, attempt and land spans with one trace id and parent links as section 3.3 says, each carrying the record hash it was projected from; projecting the same records again yields identical span ids; the child observed TRACEPARENT naming the attempt span; a receiver that refuses every request leaves the exit code and the records unchanged; no exported byte matches the prompt or the per-attempt token."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/loop_record.rs"
      - "crates/statecraft-adapter/src/environment.rs"
---

# 097: Run and loop records projected as OpenTelemetry spans

## 1. Purpose

Spec 003 makes the run record an append-only, hash-linked chain on
attest-ledger, and spec 083 adds the loop's records to the same chain. Those
records decide everything: what `run show`, `review show` and `loop show`
say, what a later invocation resumes from. They are read through this
product's verbs and nothing else.

An operator running loops on several hosts, or beside other agent tooling,
reads traces in an OpenTelemetry backend. Nothing here reaches one. This
spec adds a projection: a lossy, one-way copy of selected record fields as
spans, sent only where the operator asks. The records stay the authority. A
span names the record it came from by hash, so anything a span says can be
checked against the chain, and nothing a backend says can change the chain.

## 2. Territory

- A new crate, `statecraft-trace`, owned by this spec: the projection from
  records to spans, the OTLP/HTTP encoding and the send. Its `establishes`
  claim is added by the implementation pull request that writes it, because
  the gate refuses a claim to a crate that does not exist (section 5).
- `crates/statecraft-home/` (spec 002): the `telemetry` member of
  `home.json`.
- `crates/statecraft-run/` (spec 003): `traceContext` beside the work order
  in the intent, and the work order member `sessionMetadata` (spec 080).
- `crates/statecraft-adapter/` (spec 004): `TRACEPARENT` and `TRACESTATE` in
  the constructed environment.
- `crates/statecraft-cli/` (spec 006): the flag, and the export after a verb.
- `crates/statecraft-loop/` (spec 083): the loop's context handed to the run
  it starts.

The implementation pull request declares the `extends` edges for these
units: a draft that carries them would make the gate refuse every change to
those crates until ratification.

## 3. Behavior

### 3.1 Opt-in in the operator layer

Export is configured in `home.json`, the personal-defaults layer of spec 002
section 3.16, as `telemetry.otlp`:

| Member | Value |
|---|---|
| `endpoint` | An `http` or `https` URL. Spans are posted to `<endpoint>/v1/traces`. |
| `encoding` | `json` (OTLP/HTTP JSON). `protobuf` is reserved and refused until a later change adds it. |
| `headers` | Optional: a map from header name to the name of a secret in the store of spec 046. A header value is never written in `home.json`. |
| `timeoutMs` | Optional, 1 to 10000; default 3000. |

The project declaration cannot supply `telemetry`: where a repository's
records are sent is the operator's choice, not something a candidate or a
committed file can select (spec 002 section 3.16's third rule). A
`telemetry` member in the project block is refused naming the layer.

With no `telemetry.otlp`, nothing is sent and nothing is projected.

### 3.2 The projection

A span is computed from records already appended to the chain, never from
in-memory state. Each span has an opening record and, when it has ended, a
closing record:

| Span | Opening record | Closing record | Kind |
|---|---|---|---|
| Loop iteration | first `loop-step` intent of the iteration | `loop` record (spec 083 section 3.9) | internal |
| Run | the first attempt's intent | the run's last record inside the iteration, or the run's last record | internal |
| Attempt | the attempt's intent | its outcome record | client |
| Judge session | the judge's intent (spec 082 section 3.3) | its verdict record | client |
| Land | the `loop-step` intent of the land stage, or the delivery intent outside a loop | its outcome | internal |

- **Ids.** The trace id comes from `traceContext` (section 3.6). A span id is
  derived from the span's kind and the opening record's `record_hash`: 16 hex
  digits of that hash, the first 16 for every kind but the run, and the next
  16 for a run, which opens on the same record as its first attempt. The parent
  span id is the enclosing span's, as the table nests: loop, run, then
  attempt, judge and land under the run.
- **Times.** Start and end are the opening and closing records' `timestamp`
  values. A span with no closing record yet is not exported.
- **Status.** `OK` for `completed` and `done`, and for a judge span whose
  verdict is `findings` or `no-findings`, since the judge completed its work
  and the verdict is an attribute; `ERROR` with the outcome, verdict or stop
  word as its description otherwise, `no-verdict` included. The description
  is the closed word only.

Projecting the same records again yields the same spans byte for byte, so a
receiver that deduplicates by span id sees one span per opening record and
kind however often it is sent.

When the export runs: after a verb that appended a closing record returns,
the verb projects the spans that record closed and sends them once. It does
not queue, retry or persist spans. A span lost to a failed send can be
recomputed from the records; a verb that re-sends is out of scope.

### 3.3 Nesting

A loop iteration's run is a child of the iteration. A run started outside a
loop is a root span unless a caller's context was continued (section 3.6),
in which case its parent is the caller's span. An attempt, a judge session
and a land stage are children of their run. Retries are sibling attempts.

### 3.4 Attributes

OpenTelemetry's GenAI semantic conventions (repository
`open-telemetry/semantic-conventions-genai`, v0.1.0, all at status
Development) apply to the agent spans. Where they apply:

| Attribute | Span | Source |
|---|---|---|
| `gen_ai.operation.name` | attempt, judge: `invoke_agent`; loop, run: `invoke_workflow` | fixed |
| `gen_ai.provider.name` | attempt, judge | the value the adapter declares (spec 047's declaration gains it); omitted when undeclared |
| `gen_ai.agent.name` | attempt, judge | the adapter's name from the work order |
| `gen_ai.request.model` | attempt, judge | `providerSession.model` in the attempt record (spec 082 section 3.3), where present; omitted otherwise |
| `gen_ai.usage.input_tokens`, `gen_ai.usage.output_tokens` | attempt, judge | the attempt or judge record's token-usage fields, once a ratified spec adds them; no spec on `main` records token usage today, so both are omitted, never 0, until one does |

The conventions replaced `gen_ai.system` with `gen_ai.provider.name`; this
projection writes only the latter. Because the conventions are not stable,
the version is recorded on every export as the resource attribute
`statecraft.semconv.gen_ai` and a later change may move it.

Every span also carries:

| Attribute | Value |
|---|---|
| `statecraft.record.open` | the opening record's `record_hash` |
| `statecraft.record.close` | the closing record's `record_hash` |
| `statecraft.run.id`, `statecraft.spec.id` | from the record |
| `statecraft.attempt.number` | attempt spans |
| `statecraft.outcome` | the outcome or stop word |
| `statecraft.work_order.digest` | spec 080's digest |
| `statecraft.candidate.commit` | attempt spans, where spec 084 recorded one |
| `statecraft.session.metadata.<key>` | section 3.7 |

The resource carries `service.name = statecraft-cli` and `service.version`.
No host name, user name or path is a resource attribute.

### 3.5 What is never exported

The projection copies the fields named in section 3.4 and nothing else. It
has no "copy the detail" path. In particular it never exports a prompt, an
event or message body, a tool name with its input or output, file content, a
diff, a path, a commit message, a question or answer text, a free-text
refusal or error reason, an environment value, the operator's provider
token, a per-attempt token, a header value, or a URL with a query string.
Section 3.4's sources are identifiers, digests, numbers and words from
closed sets, plus the operator's own session metadata.

### 3.6 Trace context

At the start of `run` or `loop run`, the trace context is:

1. the caller's, when the process environment holds a `TRACEPARENT` that
   parses as W3C Trace Context version `00` with a non-zero trace id and
   parent id; `TRACESTATE` is kept with it as given;
2. otherwise the loop's, for a run a loop starts;
3. otherwise a new random trace id, generated only when export is
   configured.

The context is recorded once as `traceContext` (`traceId`, `parentSpanId`
or none, `traceState` or none, `source`: `caller`, `loop` or `generated`)
beside `detail.workOrder` in the first intent. It is not a member of the
work order and not in its digest. A malformed caller `TRACEPARENT` is
ignored, as W3C Trace Context requires, and `source` says `generated`.

When a context is in effect, the supervisor adds to the constructed
environment (spec 004 section 3.6) `TRACEPARENT =
00-<traceId>-<attempt span id>-01` and, when the caller gave one,
`TRACESTATE` unchanged. These two names join the recorded list of variables
the child received. A judge session gets the same with its own span id.

Whether a provider continues the trace is the provider's. Neither supported
provider's handling of `TRACEPARENT` has been measured here, and under spec
004 section 3.18 the child's network grant is the gateway's endpoint alone,
so a provider's own export from inside the confinement is denied. The
gateway (spec 051) forwards no trace header to the provider.

### 3.7 Session metadata

`run` and `loop run` accept `--session-metadata <key>=<value>`, repeatable.
A key is 1 to 64 characters of `[a-z0-9_.-]`; a value is 1 to 256 bytes of
UTF-8 with no control character; at most 16 pairs; a repeated key is
refused. The pairs are the work order member `sessionMetadata` (spec 080
section 3.1), default empty, written once and included in the order's
digest. A retry copies it as it copies the order. A loop passes its pairs to
every run it starts. Spec 080 has no such member: its `operator` names who
dispatched and is a single name.

Metadata is the operator's own text and is exported as given. The operator
is responsible for not placing a secret there; the product does not scan it.

### 3.8 Export failure

A send that fails, times out, or receives a non-2xx answer is reported as
one line on standard error naming the endpoint's host, the number of spans
and the error class. It changes no exit code, outcome, record or stop word,
and is not recorded on the chain: a record whose content depended on a
network answer would let the backend write into the authority. A `--json`
answer is unchanged.

## 4. Out of scope

- Metrics and logs signals; OTLP/gRPC; protobuf encoding (reserved).
- A verb that re-exports a run's spans from its records.
- Spans for individual tool calls or provider turns inside an attempt.
- Granting a confined child network access to export its own telemetry.
- Reading any OpenTelemetry data back.

## 5. Resolved decisions

**2026-12-04: the records are the authority; spans are a view.** Span ids
and times are derived from records so the view is reproducible and
checkable, and nothing flows back.

**2026-12-04: operator layer only.** Where data is sent is the operator's
consent, not a repository's: a committed declaration could otherwise send a
contributor's run data anywhere.

**2026-12-04: OTLP/HTTP JSON first.** It needs no protobuf code generation;
the workspace already resolves `ureq` with rustls for spec 038's client.

**2026-12-04: a new crate, claimed when written.** The projection and its
network client are a concern of their own; the gate's
`--fail-on-unresolved` refuses a draft that claims a crate not yet written.

**2026-12-05: implementation, the order of the changes.** The crate is
established empty first, then its dependency lines, then its code, because
spec 044's guard reviews a dependency change apart from the code that needs
it and classes a new crate's manifest as policy once it names a registry
package. The `extends` edges of section 2 are declared by the change that
first touches each unit.

**2026-12-05: a span id carries its kind; a judge with a verdict is OK.**
Found while building: the run and its first attempt both open on the
attempt's intent, so under the first-16-digits rule they shared a span id and
that attempt named itself as its parent; and every judge span read `ERROR`,
since a verdict is neither `completed` nor `done`. Section 3.2 now takes a
run's id from the next 16 digits of the same hash, a window of the same
SHA-256 output, so the projection stays a pure function of the records and
needs no further dependency; and a judge span that reached `findings` or
`no-findings` is `OK`. Decided by the orchestrator under the owner's
delegation.

**2026-12-05: implementation, the dependency lines.** The trace crate takes
`getrandom`, `serde`, `serde_json`, `statecraft-secret` and `ureq` at the
versions other crates here already name, so no registry package joins or
moves in the lockfile. `statecraft-run`, `statecraft-home` and
`statecraft-cli` take it by path; the trace crate depends on no crate of this
workspace but the secret type, so each edge is acyclic. The files are named,
quoted, in a comment of the front matter, as spec 083's are.

**2026-12-05: implementation, the projection's open choices.** Section 3.2
names the records and leaves these to the projection, which the trace crate
fixes: a run's last record inside an iteration leaves out the loop's own
`loop-step` records, as spec 083's run version does; a run named by several
iterations is projected once, under the first; a land span runs from the
iteration's first `land-*` step intent to the outcome of its last, whose word
is `done` for exit 0, `abandoned` for an abandoned step, and otherwise its
reason or `failed`; a run's outcome is its latest attempt outcome; span names
are `loop`, `run`, `attempt` and `land`; and a record whose timestamp is not
RFC 3339 opens or closes no span.

**2026-12-05: implementation, the digest and the retry of session metadata.**
`sessionMetadata` enters the work order's digest only when it holds a pair,
and is absent from the order's JSON when it holds none, so an order given no
metadata keeps the bytes and the digest it had (R-1). A retry given no pairs
copies the recorded ones; a retry given other pairs is refused under
`sessionMetadata`, as a changed adapter is, because the pairs are a member of
the order a retry copies.

**2026-12-05: implementation, the export at the verb.** A verb notes the
chain's length when it starts and, after its answer is written, sends the
spans whose closing record it appended. A `telemetry` member the operator's
layer cannot use, or one the project declaration carries, turns export off
for that invocation with one line on standard error, as a failed send does;
it refuses no run, because nothing about export changes one (section 3.8).
Section 3.1 names a header value by a secret in spec 046's store, and spec
046 defines a type and no store: until one exists, an endpoint with headers
is sent nothing and the invocation prints why, rather than sending without
them. Every `prepare-workspace` intent opens an attempt span; its `judge`
member is spec 029's resolution, and a judge session opens on its own
intent.

**2026-12-05: implementation, the loop's context.** `loop run` resolves its
context once, after admission, by rules 1 and 3 of section 3.6, and hands
it to every run it starts; that run records it with `source: loop` unless
the caller's `TRACEPARENT` decides first, as rule 1 orders. The projection
derives the iteration's span from the run's recorded context, so the loop
appends nothing new. The hand-off is in the command binding's world over
the driver (`crates/statecraft-cli/`), which calls `run`'s entry point;
`crates/statecraft-loop/` builds the run step's argument vector from the
flags it is given and needed no change, so this pull request declares no
edge on it. The session metadata pairs reach each run as
`--session-metadata` flags on that vector, so the step record names them.

**2026-12-05: implementation, judge spans.** A judge span opens on a
`judge-session` intent and closes on the `review-verdict` record of the
same run, attempt, check and slot; a session that was not launched, or is
still running, has no verdict and is not projected, and an oversized diff
appends no intent and so opens no span. Its `gen_ai.request.model` is the
verdict record's `reviewJudge.model`, the judge's own counterpart of the
attempt's `providerSession.model`, and its `gen_ai.agent.name` is the work
order's adapter. The judge child's `TRACEPARENT` names the span of the
intent appended just before it is launched, and `review run` sends the
spans its verdicts closed after its answer, as `run` does.

**2026-12-05: implementation, land spans outside a loop.** Section 3.2's
land row names "the delivery intent outside a loop" and "its outcome".
Spec 082 records a delivery as one `delivery` record per effect (commit,
push, pull request, disarm) in state `intent`, then one in `done` or
`failed`; so each such intent, closed by the next record of the same
attempt and effect in `done` or `failed`, is a land span under the run, and
`done` and `failed` meet section 3.2's status rule as written. The `end`
record `land record` appends has no intent and opens no span. Inside a
loop the land stage's steps are the land span, as the row says, and the
delivery records add none. `land open` and `land record` send what they
closed after their answer. A run outside a loop closes on its last record,
so each of these verbs also re-sends the run span with its later end and
the same span id; a verb that appends to a run and closes no span of its
own (`accept`, `review decide`) sends nothing.

## Verification

V-1 is one end-to-end procedure over the whole projection, not over section
3.8 alone. Against a local OTLP/HTTP receiver it checks, in order: section 3.3's
nesting and one trace id across loop, run, attempt and land spans; section
3.2's reproducibility, by projecting the same records twice and comparing span
ids; section 3.6's `TRACEPARENT` as the child observed it; section 3.8's export
failure, with a receiver that refuses every request; and section 3.5, by
searching every exported byte for the prompt and the per-attempt token. The
commands are written with the implementation, which claims the crate that
holds them.

```verify:cli
cargo test -p statecraft-trace --locked
cargo test -p statecraft-home --locked --lib telemetry::
cargo test -p statecraft-run --locked --test trace_records
cargo test -p statecraft-cli --locked --test loop_run v1_
cargo test -p statecraft-cli --locked --test loop_run loop_run_refuses_a_malformed_session_metadata_pair
cargo test -p statecraft-cli --locked --test run_startup a_configured_run_exports_its_spans_and_the_child_sees_the_attempt_span
cargo test -p statecraft-cli --locked --test run_startup an_unconfigured_run_has_no_trace_context
cargo test -p statecraft-cli --locked --test run_startup a_refused_export_changes_nothing_but_standard_error
cargo test -p statecraft-cli --locked --test land land_open_outside_a_loop_sends_its_land_spans
```
