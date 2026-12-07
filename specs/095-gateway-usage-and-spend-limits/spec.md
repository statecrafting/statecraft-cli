---
id: "095-gateway-usage-and-spend-limits"
title: "The provider gateway accounts each attempt's tokens, a pinned catalog prices them, and a work order may limit tokens or cost"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 003, 004, 013, 051 and 080. Spec 051's gateway relays every
  provider response an unwitnessed authenticated attempt receives and reads
  nothing in it, and spec 080's budget is wall-clock seconds only. The one
  cost this product records is the provider's own `total_cost_usd` claim on
  the child's event stream, which is child-attested. This spec has the
  gateway read the usage fields of each provider response as it relays it,
  keeping no body, and fold them per model into the attempt's outcome as the
  supervisor's own observation. A pinned, versioned price catalog compiled
  into the binary derives a cost from those tokens; a model the catalog does
  not name is `unpriced`, never guessed. The work order gains an optional
  token limit and an optional cost limit, and a spent limit ends the attempt
  `interrupted` exactly as a spent time budget does.
amends:
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "013-supervised-wire-witness"
  - "051-host-held-provider-credentials"
  - "080-work-order-and-questions"
extends:
  # The usage tap in the gateway, the per-attempt totals and the refusal of
  # a forward once a limit is spent.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The route names its usage dialect and the paths whose responses carry
  # usage.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # The work order's two limits, the price catalog as data in the crate, and
  # the outcome's `usage`.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The two `run` flags and the supervisor's stop.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "013-supervised-wire-witness"
  - "051-host-held-provider-credentials"
  - "080-work-order-and-questions"
obligations:
  - id: "R-1"
    kind: requirement
    text: "For an attempt delivered through the gateway, the attempt's outcome records, per model, the requests seen and the input, output, cache-creation and cache-read tokens the provider's responses reported, attested by the supervisor, and states how many requests were incomplete or unreadable."
    anchor: "3-1-what-the-gateway-reads"
  - id: "I-1"
    kind: invariant
    text: "The gateway writes no request or response body to any file or record and holds at most one bounded event or body prefix of a response in memory at a time; a usage field it did not see is absent, never zero."
    anchor: "3-2-a-stream-that-is-cut"
  - id: "R-2"
    kind: requirement
    text: "Cost is derived from recorded tokens and the price catalog the binary was built with, named by version and digest; a model the catalog does not name is unpriced, and no cost is ever recorded as authoritative over tokens."
    anchor: "3-3-the-price-catalog"
  - id: "R-3"
    kind: requirement
    text: "A work order may carry a token limit and a cost limit; when either is spent the gateway forwards no further request, the supervisor stops the attempt with its descendants, and the outcome is interrupted under a guard naming the limit."
    anchor: "3-4-the-limits"
  - id: "R-4"
    kind: requirement
    text: "A run that sets a token or cost limit is refused at dispatch when its attempt would not be delivered through the gateway, and a cost limit with unpriced usage stops the attempt interrupted rather than continuing without a ceiling."
    anchor: "3-5-where-there-is-no-gateway"
  - id: "V-1"
    kind: verification
    text: "Against a recording stand-in provider, streamed and unstreamed responses fold into per-model totals; a cut stream records what it carried and marks the request incomplete; a spent token or cost limit refuses the next forward and ends the attempt interrupted; a witnessed or route-less run with a limit is refused at dispatch."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/provider_token/gateway.rs"
      - "crates/statecraft-run/src/work_order.rs"
---

# 095: The gateway accounts tokens and cost; a work order may limit them

## 1. Purpose

Spec 080 section 3.7 bounds an attempt by wall-clock seconds and nothing
else. Seconds are a poor proxy for what an attempt spends: a session waiting
on a slow test costs nothing, and one that rereads a large tree in a loop can
spend heavily inside its 900 seconds.

What is recorded about spend today is the provider's own claim. Spec 004
section 3.5 case 5 reports `total_cost_usd` from the result event on the
child's stream, `unknown` when absent and never zero
(`crates/statecraft-adapter-claude-code/src/stream.rs`, the `Event::Result`
mapping). That stream is written by the supervised process, so the number is
child-attested, and it arrives only when the session ends.

Spec 051's gateway is the one place every provider response of an
unwitnessed authenticated attempt passes through the supervisor
(`crates/statecraft-home/src/provider_token/gateway.rs`, `relay_response`).
It relays those bytes and reads none of them. The usage the provider reports
is in them, on a TLS connection the supervisor opened and verified. Reading
it there gives a running count the supervisor itself observed, early enough
to stop an attempt before the session ends.

`F-06` in the decision record defers cost ceilings and is reopened by "a run
that spends against a metered resource without a floor". Every run on an API
key is one. Ratifying this spec is the owner's act that lifts `F-06` for the
two limits of section 3.4 only; model selection and quota parking stay
deferred.

## 2. Territory

This spec owns no crate. A `draft` declares no `extends` edge, because the
coupling step refuses a changed path a draft spec owns; the implementing
change, after ratification, declares one additive edge on each directory
below.

- `crates/statecraft-home/` (spec 002's, extended): the usage tap in the
  gateway, the per-attempt totals, the refusal of a forward once a limit is
  spent.
- `crates/statecraft-adapter-claude-code/` (spec 004's, extended): the route
  names its usage dialect and the paths whose responses carry usage.
- `crates/statecraft-run/` (spec 003's, extended): the work order's two
  limits, the price catalog as data in the crate, and the outcome's `usage`.
- `crates/statecraft-cli/` (spec 006's, extended): the two `run` flags and
  the supervisor's stop.

## 3. Behavior

### 3.1 What the gateway reads

The route (`statecraft_adapter_claude_code::gateway::Route`) gains a usage
dialect and the request paths whose responses carry usage. For Claude Code
the dialect is `anthropic-messages` and the path is `POST /v1/messages` with
any query. A response to any other path, the preflight included, is relayed
as today and counted nowhere.

For a usage-bearing response with a `2xx` status the gateway reads, as the
bytes pass to the child and without delaying them:

- **Streamed** (`content-type: text/event-stream`): the `data:` line of the
  `message_start` event, for `message.model` and `message.usage`
  (`input_tokens`, `cache_creation_input_tokens`, `cache_read_input_tokens`,
  `output_tokens`), and of each `message_delta` event, for `usage`, whose
  `output_tokens` is cumulative and replaces the earlier value. A later
  `message_delta` that carries input or cache counts replaces those too.
- **Not streamed** (`application/json`): the body's `model` and `usage`.

Each field is decoded as a non-negative integer by a typed decoder of those
named fields; anything else in the event is not decoded. A response with a
non-`2xx` status is counted as a request with its status class and no usage.

The gateway keeps, per attempt and per model, the requests seen and the sum
of each token class. When the attempt has an outcome the supervisor writes
them into the outcome's detail as `usage`:

```json
"usage": {
  "source": "gateway",
  "models": {
    "<model>": { "requests": 0, "inputTokens": 0, "outputTokens": 0,
                 "cacheCreationInputTokens": 0, "cacheReadInputTokens": 0 }
  },
  "incompleteRequests": 0,
  "unreadableRequests": 0,
  "refusedRequests": 0,
  "cost": { "catalog": "<version>:<digest>", "microUsd": 0, "unpriced": [] }
}
```

`usage` is the supervisor's observation, not child-attested: the bytes came
from the provider over a connection the gateway verified. The provider's
`total_cost_usd` on the stream stays recorded where it is today, as the
provider's claim, and is never used for a limit.

The gateway asks the provider for an unencoded response by sending
`Accept-Encoding: identity` in place of the child's value. A response that is
content-encoded anyway is relayed unchanged and counted as unreadable.

### 3.2 A stream that is cut

Usage arrives in pieces: input and cache counts in `message_start`, the
final output count in the last `message_delta`. A stream that ends, or is
cut, before its `message_stop` event leaves the request **incomplete**: the
fields seen are added to the totals, the fields not seen are absent, and the
request is counted under `incompleteRequests`. When that count is non-zero
the totals are a lower bound and the record says so by that count. A
`message_start` never seen leaves the model unknown; the request is counted
under `unreadableRequests` and adds no tokens.

The gateway holds at most one event line, up to 1 MiB, or for an unstreamed
body its first 4 MiB, in memory while reading. Past either bound the request
is unreadable and the bytes are still relayed. Nothing the gateway reads is
written to a file or a record except the integers above and the model name,
itself cut to 128 bytes.

### 3.3 The price catalog

Prices are data, not logic. The catalog is one JSON document committed in
`crates/statecraft-run/` and compiled into the binary, so a build has exactly
one catalog and its identity is fixed by the build. It carries a `version`,
the date its prices were read and the source each price was read from, and
per provider and exact model name a price per million tokens, in micro-USD,
for input, output, cache creation and cache read. Its identity is
`<version>:<sha256 of its bytes>`.

Cost is `sum(tokens x price) / 1e6` per class and model, in integer
micro-USD, rounded up per model. A model whose exact name the catalog does
not carry is listed under `unpriced` and adds nothing; no prefix, family or
nearest model is ever substituted. A catalog change is a source change under
this spec's territory, reviewed as any other, and never fetched at run time.

Tokens are the fact and cost is derived from them. A later catalog may
re-price a recorded attempt from its tokens; no record's tokens are ever
derived from a cost.

### 3.4 The limits

Spec 080 section 3.1's work order gains two optional members:

| Member | Flag | Default | Rule |
|---|---|---|---|
| `budgetTokens` | `--budget-tokens <n>` | absent | A whole number from 1 to 10^9. Counts input, output, cache-creation and cache-read tokens of every model. |
| `budgetCost` | `--budget-cost <usd>` | absent | A decimal in US dollars with at most six places, from 0.000001 to 10000. Recorded as `budgetCostMicroUsd`, beside `priceCatalog`, the catalog identity used. |

`budgetSeconds` (`--budget`) is unchanged and always applies. An absent
member is omitted from the canonical JSON the work order's digest covers, so
an order that sets neither has the digest it has today. A retry under spec
080 section 3.1 that states another value for either is refused naming the
member, as for the other members.

A limit is **spent** when the attempt's running total, as section 3.1 counts
it, reaches it. From that moment the gateway forwards no further request of
the attempt and answers each with `429` and no forward, counted under
`refusedRequests`; the supervisor, at its next poll, stops the process group
with its descendants and the outcome is `interrupted` under the guard
`budget-tokens` or `budget-cost`. That is spec 004 section 3.13's deadline
row, with the same reasoning: nothing about the work was judged. The record
states each limit, the total at the stop and the request in flight, if any.

A request in flight when the limit is reached is relayed to its end, since
its usage is only known as it arrives, so an attempt may exceed a limit by
at most that one request's usage. The record shows by how much.

Time spent with a question open (spec 080 section 3.7) does not affect
either limit, because no request is made while a call is held.

### 3.5 Where there is no gateway

The gateway is on one path only: an unwitnessed authenticated attempt (spec
051 section 3.4).

- **A witnessed attempt** keeps spec 042's delivery and passes through no
  gateway (spec 051 section 5, 2026-10-31). Its outcome records `usage` as
  `unknown`, never zero. The witness sidecar parses the provider's stream
  (spec 013 section 3.4), but whether its bounded artifacts carry usage
  fields is not established; until a spec reads them, nothing is claimed.
- **An adapter with no gateway route**, which today is the Codex adapter
  (spec 055: its credential is a document in a per-run `CODEX_HOME`, and
  `crates/statecraft-adapter-codex/` declares no route), records `usage` as
  `unknown`. Its stream's `turn.completed` usage
  (`crates/statecraft-adapter-codex/src/stream.rs`) stays child-attested and
  is not a source for a limit. A dialect for the OpenAI Responses API is
  named here as `openai-responses` for the route that adapter may later
  declare, and is not specified further.

A run whose work order sets `budgetTokens` or `budgetCost` and whose attempt
would take either path is refused at dispatch with `work-order-refused`
naming the member and the reason: a ceiling that cannot be counted is not a
ceiling. With `budgetCost` set, the first usage of an unpriced model stops
the attempt `interrupted` under `budget-cost-unpriced`, for the same reason;
a token limit is unaffected by pricing.

### 3.6 The amended specs

- **Spec 003 section 4** and **spec 004 section 4**: "cost or spend control"
  and "cost ceilings" leave the out-of-scope lists for the two limits of
  section 3.4; quota parking and model selection stay.
- **Spec 013 I-2**: the supervisor parses no traffic of a witnessed
  attempt. For an unwitnessed attempt the gateway, already in the supervisor
  under spec 051, decodes the named integer fields of section 3.1 from
  responses it received over its own verified TLS connection, bounded as
  section 3.2 says, and interprets nothing in them as a command.
- **Spec 051 section 3.1**: the gateway reads usage as section 3.1 says, and
  sets `Accept-Encoding: identity`. It still writes the operator's token
  nowhere, and now also writes no body anywhere.
- **Spec 080 section 3.1**: the table gains the two rows of section 3.4.
  **Section 3.7**: a spent token or cost limit stops the attempt as a spent
  time budget does.

No acceptance command of the amended specs is replaced, so this spec
declares no `amends_verification`.

## 4. Out of scope

- Usage of a witnessed attempt, and composing the gateway with the witness
  (spec 051 section 4).
- A Codex gateway route and the `openai-responses` dialect's fields.
- A limit across runs, a daily or monthly ceiling, and quota parking.
- Choosing or switching a model to stay inside a limit (`F-06`).
- A limit that pauses and asks to extend: a stopped print-mode session
  cannot be resumed (spec 080 section 3.7).
- Fetching prices at run time, or an operator-supplied catalog.
- Currencies other than US dollars.

## 5. Resolved decisions

**2026-12-04: the gateway, not the stream, is the source.** The stream's
`total_cost_usd` is the child's testimony and arrives at the end. The
gateway sees each response as the provider sent it, while the attempt runs,
which is what a limit needs.

**2026-12-04: tokens are recorded, cost is derived.** Prices change; tokens
do not. Recording tokens with the catalog identity keeps every past cost
recomputable and every limit reproducible from the record.

**2026-12-04: unpriced is not cheap.** A model missing from the catalog
contributes no cost and is named, and under a cost limit it stops the
attempt. Guessing from a model family would make a ceiling depend on a
naming convention.

**2026-12-04: the catalog is compiled in.** A catalog read from the home or
the network would let the same binary judge the same usage differently; a
compiled catalog is pinned by the build, reviewed as source, and named in
every record that used it.

**2026-12-04: the overshoot is one request.** Cutting a response mid-stream
would leave the session holding a partial answer it may act on, and the
tokens were already spent. The limit stops the next request and the
attempt; the record shows the excess.

**2026-12-06: cache creation is priced at the one-hour write rate.** The
usage field `cache_creation_input_tokens` does not say which cache duration
was written, and the provider charges more for the longer one. Pricing every
written token at the higher rate means a cost limit can stop an attempt early
but never late.

**2026-12-06: a model with tiered prices is left out of the catalog.** A
model whose price per token depends on the request's length cannot be stated
as one price per class, so it is unpriced: under a cost limit it stops the
attempt rather than being counted at the lower tier.

**2026-12-06: a cost limit is retried only under its own catalog.** A retry
copies the work order, `priceCatalog` included. A build that carries another
catalog would count the copied limit with prices the run was not dispatched
under, so that retry is refused naming `priceCatalog`, as another value for
a member is.

**2026-12-06: a rejected request is counted by its status class.** Section
3.1 counts a usage-bearing request the provider answered outside `2xx` with
no usage and no model. It is recorded under `rejectedRequests`, keyed `4xx`
or `5xx`, beside the other counts, so no model's request count is guessed.

**2026-12-06: an unreadable request keeps what it already carried.** A
stream can pass a bound or fail to decode after its `message_start` named the
model. It is counted under `unreadableRequests`, and the classes it reported
before then stay in that model's totals: they were spent, and dropping them
would lower a running total a limit is counted against.

**2026-12-06: the stop is recorded beside the usage as `spendLimits`.**
Section 3.4 asks the record to state each limit, the total at the stop, the
request in flight and the excess, and names no member for them. The
outcome's detail carries them as `spendLimits`: the limits and catalog, the
guard with the totals and requests in flight both when the limit was reached
and when the supervisor stopped the attempt, the final totals, and the excess
over each limit.

**2026-12-06: a limit with no gateway after admission is refused.** The
dispatch check of section 3.5 decides from the adapter's declaration and the
witness. Should the admission still open no gateway for an attempt whose
order sets a limit, the attempt is refused before the child starts rather
than run without a ceiling.

Prior art: a local gateway that wraps coding agents and accounts usage at the
redirected base URL (NVIDIA NeMo Relay CLI); cited for the idea only.

## Verification

Pending implementation. Each line is one command, and each
names a test the implementing change adds.

```verify:cli
cargo test -p statecraft-home --locked --lib provider_token::gateway::usage
cargo test -p statecraft-run --locked --test price_catalog
cargo test -p statecraft-run --locked --test work_order budget_
cargo test -p statecraft-cli --locked --test run_startup spend_limit_
```
