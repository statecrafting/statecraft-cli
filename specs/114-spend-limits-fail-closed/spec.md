---
id: "114-spend-limits-fail-closed"
title: "Under a token or cost limit the gateway forwards only what it can count, an unreadable response stops the attempt, and the overshoot is the requests in flight"
status: approved
implementation: complete
created: "2026-12-06"
summary: >
  Amends spec 095. Under a token or cost limit, spec 095's gateway forwards
  every request and counts only `POST /v1/messages`, so a child can spend
  through another billed endpoint or a spelling of the usage path the
  provider accepts; and a response the gateway cannot read adds no tokens
  and stops nothing, so a token limit may never be reached. While the work
  order sets a limit, the gateway now forwards only the byte-exact usage
  path, answers everything else locally with 403 and counts it under
  `uncountedRequests`, and the first unreadable usage-bearing request stops
  the attempt `interrupted` under `budget-unreadable`. Spec 095's claim that
  a limit is overshot by at most one request is corrected: the bound is the
  requests in flight when the limit is reached, counted from admission. An
  attempt with no limit is forwarded and recorded exactly as before.
amends:
  - "095-gateway-usage-and-spend-limits"
extends:
  # Closed forwarding, the unreadable stop and the in-flight count, in the
  # gateway and its meter.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
  # The usage record's `uncountedRequests`.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The run path's test of an unreadable response under a limit.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "051-host-held-provider-credentials"
  - "080-work-order-and-questions"
  - "095-gateway-usage-and-spend-limits"
obligations:
  - id: "R-1"
    kind: requirement
    text: "While the attempt's work order sets budgetTokens or budgetCost and no limit is yet spent, the gateway forwards a request only when its method is POST and its target's path, the part before the first `?`, is byte for byte /v1/messages; the preflight is answered locally as before; every other request is answered 403 with section 3.1's body, is never forwarded, and is counted under usage.uncountedRequests."
    anchor: "3-1-closed-forwarding-under-a-limit"
  - id: "R-2"
    kind: requirement
    text: "While a limit is set, the first usage-bearing request counted unreadable, including one whose response head never arrived or did not read and one whose stream ended before naming its model, spends the limit under the guard budget-unreadable: every later request is refused 429 unforwarded, the supervisor stops the attempt, and the outcome is interrupted with spendLimits.stop.guard budget-unreadable."
    anchor: "3-2-a-response-that-cannot-be-read"
  - id: "R-3"
    kind: requirement
    text: "A usage-bearing request is in flight from the moment the gateway admits it for forwarding until its reading ends; spendLimits.stop.requestsInFlightAtLimit and requestsInFlightAtStop count every such request, and the record states the overshoot as exceededBy, bounded by the usage of the requests in flight when the limit was reached."
    anchor: "3-3-the-overshoot"
  - id: "I-1"
    kind: invariant
    text: "An attempt whose work order sets neither limit is forwarded, counted and recorded exactly as spec 095 alone requires: no request is refused for its path, an unreadable response stops nothing, the forwarded bytes are unchanged, and the usage record gains no member."
    anchor: "3-4-an-attempt-with-no-limit"
  - id: "I-2"
    kind: invariant
    text: "An uncountedRequests key is a method and a path shape of lowercase letters, underscores and version segments only, never a query, header, body, token or credential; any other path is written other, at most 16 keys are kept before further ones count under other, and no new record member, error or Debug output carries the operator's or the attempt's token."
    anchor: "3-1-closed-forwarding-under-a-limit"
  - id: "V-1"
    kind: verification
    text: "Against a recording stand-in provider under a limit: a billed path other than the usage path and every spelling of the usage path but the exact one are answered 403 and never reach the provider, and are counted; an encoded, undecodable or never-arriving response spends the limit under budget-unreadable and the next request is refused 429; a request awaiting its response head is counted in flight; with no limit the same requests are forwarded byte for byte and nothing stops; and through the built binary an unreadable response under a token limit ends the attempt interrupted under budget-unreadable."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/provider_token/gateway.rs"
      - "crates/statecraft-home/src/provider_token/gateway/usage.rs"
---

# 114: Under a limit the gateway forwards only what it can count, and an unreadable response stops the attempt

## 1. Purpose

Spec 095 gave a work order a token limit and a cost limit, counted by the
provider gateway from the usage the provider reports. An independent security
review of its implementation found the limits fail open in two places, and one
sentence of spec 095 claims a bound it does not have.

1. **Uncounted forwarding.** Spec 095 section 3.1 counts responses to
   `POST /v1/messages` only, and a response to any other path is "relayed as
   today and counted nowhere" (`Route::carries_usage` in
   `crates/statecraft-adapter-claude-code/src/gateway.rs`; `serve` in
   `crates/statecraft-home/src/provider_token/gateway.rs`). Under a limit a
   child can spend through another billed endpoint, such as
   `POST /v1/messages/batches`, or a spelling of the usage path the provider
   may accept, such as `/v1/messages/`, and the gateway forwards it with the
   operator's credential and counts nothing. (`//v1/messages` is already
   answered 400 under spec 051 section 5, 2026-11-01.)
2. **Uncountable responses.** Spec 095 sections 3.1 and 3.2 count a response
   the gateway cannot read (content-encoded despite `Accept-Encoding:
   identity`, past a bound, undecodable, or never arrived) under
   `unreadableRequests` and add no tokens; spec 095 section 3.5 stops a cost
   limit only for an unpriced model. A response the provider billed but the
   gateway could not read therefore moves no total, and a limit fed only such
   responses is never reached.
3. **The overshoot.** Spec 095 section 3.4 says an attempt may exceed a limit
   by at most one request's usage. The gateway serves each connection on its
   own thread, so every request forwarded before the limit was reached is
   relayed to its end: the bound is the requests in flight then, not one.
   The meter also counted a request as in flight only once its response head
   had arrived, so a request forwarded and still awaiting its head was in
   neither count.

A limit that cannot be counted must refuse. This spec makes both gaps refuse,
and only where a limit is set: an attempt with no limit behaves exactly as
spec 095 alone has it.

## 2. Territory

No file is claimed. The gateway and its meter are
`crates/statecraft-home/` (spec 002's), the usage record is
`crates/statecraft-run/` (spec 003's), and the run path's test is in
`crates/statecraft-cli/` (spec 006's). The adapter's route
(`crates/statecraft-adapter-claude-code/`, spec 004's) is unchanged: its
`usage_paths` and preflight are the closed list section 3.1 reads.

## 3. Behavior

### 3.1 Closed forwarding under a limit

While the attempt's work order sets `budgetTokens` or `budgetCost` (spec 095
section 3.4), the gateway sorts each admitted request, after the attempt
token is checked and in this order:

1. **The preflight**, the route's exact `HEAD /api/hello`: answered `200`
   locally and forwarded nowhere, as spec 051 section 5 has it.
2. **A spent limit**: every other request is answered `429` and counted under
   `refusedRequests`, unforwarded, as spec 095 section 3.4 has it.
3. **The usage path**: a request whose method is `POST` and whose target's
   path, the bytes before the first `?`, is byte for byte one of the route's
   `usage_paths` (`/v1/messages`) is forwarded and its response counted, as
   spec 095 section 3.1 has it. The query is not part of the match, as it is
   not in spec 095.
4. **Anything else** is answered locally and never forwarded:

   ```
   HTTP/1.1 403 Forbidden
   Content-Type: application/json
   Content-Length: <n>
   Connection: close

   {"type":"error","error":{"type":"permission_error","message":"statecraft: this attempt has a token or cost limit, and the gateway forwards only requests it can count; this one was not forwarded"}}
   ```

   It is counted in the outcome's `usage` under `uncountedRequests`, an
   object of counts keyed `"<method> <path shape>"`.

The gateway does not normalize a path and does not need to know how the
provider does: it forwards only the one exact spelling, so every other
spelling the provider might route to the same endpoint is refused rather than
forwarded uncounted.

The closed list is the usage path and the preflight, because they are all the
evidence shows the client sends through the gateway (section 5). Extending it
is a later amendment that cites a measurement, names the path, and says why
its responses carry no model usage or how they are counted.

**The key.** A path shape is the target's path when it has at most five
segments, each of at most 32 bytes, each either lowercase ASCII letters and
underscores or `v` followed by one or two digits, and the whole of at most
128 bytes; any other path is written `other`, and a method longer than 16
bytes is written `OTHER`. At most 16 distinct keys are kept, and a request
whose key would be the seventeenth is counted under the key `other`. So the record names the
endpoint a measured client needed, such as `POST /v1/messages/count_tokens`,
and cannot carry a query, a hex run long enough to be a token, or an
unbounded number of keys. `uncountedRequests` is omitted when empty.

### 3.2 A response that cannot be read

While a limit is set, the first usage-bearing request counted under
`unreadableRequests` spends the limit, with the guard `budget-unreadable`.
That is every case spec 095 counts there:

- the response head never arrived or did not read (spec 095 section 3.2, the
  forwarded request whose response never arrived);
- a `2xx` response that is content-encoded, or in neither dialect form;
- a stream whose event line passed 1 MiB, an unstreamed body past 4 MiB, or a
  usage field that did not decode;
- a stream that ended before its `message_start` named a model.

From then on the attempt stops as a spent limit does (spec 095 section 3.4):
every later request is refused `429`, the supervisor stops the process group
at its next poll, and the outcome is `interrupted`, with
`spendLimits.stop.guard` `budget-unreadable` and `spendLimits.stop.detail`
saying that a usage-bearing response could not be read, so the limit cannot
be counted. A token limit or a cost limit reached by the same observation is
recorded under its own guard instead; the first guard reached is the one
recorded.

A response the provider answered outside `2xx` is still counted under
`rejectedRequests` and stops nothing: the provider reports no usage for it
(spec 095 section 5, 2026-12-06).

### 3.3 The overshoot

Spec 095 section 3.4's last paragraph and its section 5 entry "the overshoot
is one request" are replaced by this:

A request is in flight from the moment the gateway admits it for forwarding,
past the refusal check, until its reading ends. Every request in flight when
the limit is reached is relayed to its end, because its usage is known only
as it arrives and cutting it would leave the session holding a partial
answer; so an attempt may exceed a limit by the usage of the requests in
flight at that moment, however many there are. The record shows them:
`spendLimits.stop.requestsInFlightAtLimit` and
`spendLimits.stop.requestsInFlightAtStop` count every such request, including
one still awaiting its response head, and `spendLimits.exceededBy` states the
excess.

### 3.4 An attempt with no limit

An attempt whose work order sets neither member is unchanged: every request
that passes spec 051's checks is forwarded byte for byte as before, an
unreadable response is counted and stops nothing, and the usage record is the
one spec 095 writes, with no `uncountedRequests` member.

### 3.5 Cases

| Under a limit, not yet spent | Answer | Forwarded | Counted under |
|---|---|---|---|
| `HEAD /api/hello` | `200` | no | nothing |
| `POST /v1/messages`, any query | the provider's | yes | `models`, as spec 095 |
| `POST /v1/messages/batches`, `POST /v1/messages/count_tokens`, `GET /v1/models` | `403` | no | `uncountedRequests` |
| `POST /v1/messages/`, `POST /v1//messages`, `POST /v1/%6Dessages`, `POST /V1/messages`, `POST /v1/./messages` | `403` | no | `uncountedRequests` |
| `GET /v1/messages` | `403` | no | `uncountedRequests` |
| `POST //v1/messages` | `400` (spec 051) | no | nothing |
| `POST /v1/messages`, response content-encoded, oversized, undecodable or never arrived | the provider's bytes, or none | yes | `unreadableRequests`; the limit is spent, `budget-unreadable` |
| Any request after a limit is spent | `429` | no | `refusedRequests` |

With no limit, every row but `//` and the preflight is forwarded, and nothing
is refused or stopped for its path or its readability.

### 3.6 The amended spec

- **Spec 095 section 3.1**: "A response to any other path, the preflight
  included, is relayed as today and counted nowhere" holds only for an
  attempt with no limit; under a limit section 3.1 here applies.
- **Spec 095 section 3.4**: the overshoot is section 3.3 here.
- **Spec 095 section 3.5**: beside an unpriced model under a cost limit, an
  unreadable usage-bearing response stops an attempt under either limit.
- **Spec 095 section 5, "the overshoot is one request"**: superseded by
  section 3.3 here.

No acceptance command of spec 095 is replaced, so this spec declares no
`amends_verification`.

## 4. Out of scope

- **A strict overshoot bound.** Once the running total is within some margin
  of a limit, the gateway could admit one usage-bearing request at a time,
  so the overshoot is at most one request's usage. It costs latency only near
  the limit and is not built here.
- **A stream the child cuts.** A child that closes its connection after a
  stream's `message_start` and before its final `message_delta` leaves the
  request `incomplete`: its input and cache counts are added, its output is
  not. The total is a lower bound and still grows with every request's input,
  so the limit is reached, later than it should be. Keeping the provider
  connection open after the child leaves, to read the final count, would
  close this and spend output the child never receives; that choice is a
  later amendment's.
- **Extending the closed list**, which needs a measurement (section 5).
- Retrying an attempt a transient provider failure stopped: the attempt is
  `interrupted` and a retry is an operator's act under spec 080 section 3.1.

## 5. Resolved decisions

**2026-12-06: the closed list is the usage path and the preflight, on the
evidence there is.** The only record of the paths Claude Code sends through
the base-URL override is spec 051 section 5, 2026-10-21: Claude Code 2.1.307,
`claude -p`, unconfined, against a listener that answered 401, received
`HEAD /api/hello` and then `POST /v1/messages` twice. The confined live
sessions of 2026-11-04 (2.1.318) completed through the gateway, but the
gateway records no request line, so they show that forwarding everything
works, not which paths were sent. The provider captures committed for specs
052, 091 and 099 (`crates/statecraft-adapter-claude-code/testdata/stream/`)
are the child's own event stream, taken without the gateway, and carry no
request line; the runs of specs 079, 091 and 102 retain the same stream and
no path. Nothing shows Claude Code 2.1.337 sending another path, and nothing
shows it does not. So the list holds what is shown, a refused request is
counted by its path shape (section 3.1) so the first limited run names
anything missing, and an addition is a later amendment.

**2026-12-06: the exact spelling, not a normalized one.** Matching after the
provider's normalization would need that normalization specified and kept
current. Forwarding only the byte-exact path the client is measured to send
needs neither, and refuses every other spelling, so no variant is forwarded
uncounted.

**2026-12-06: 403 with an error body in the provider's shape.** A refused
path is not a spent limit, so it is not `429`, which the client retries with
backoff. `403` with a `permission_error` body in the Messages API's error
form is an answer the client already reads as a refusal it does not retry,
and the message names this product so an operator reading the child's error
knows where it came from.

**2026-12-06: a spent limit is checked before the path.** Spec 095 answers
every request after a limit is spent `429`; keeping that order leaves spec
095's record of a spent attempt unchanged and puts each request in exactly
one count.

**2026-12-06: a transient failure under a limit stops the attempt.** A
forwarded request whose response never arrived may have been billed. Under a
limit it spends the limit like any unreadable response, so a provider
connection reset ends a limited attempt `interrupted` under
`budget-unreadable` where an unlimited one would retry. A limit that cannot
be counted refuses; the record says which request it was.

**2026-12-06: in flight is counted from admission.** Spec 095's meter opened
a request's count when its response head arrived. A request admitted and
still awaiting its head is as much in flight, so it is counted from the
moment it passes the refusal check, which is also the moment after which it
can no longer be refused.

**2026-12-07: a refusal is counted when it is decided.** `refusedRequests`
counts each request the gateway refused after a limit was spent, at the
moment it refuses, before the `429` is written. The supervisor stops the
process group at its next poll, so the child may be stopped before it
records an answer it was sent, or before the answer reaches it. A test
through the built binary therefore holds the child's recorded `429`s at or
below `refusedRequests`, and `refusedRequests` at or below the requests the
child made after the limit, rather than equal to what the child recorded.
That no request after the limit reaches the provider is unchanged.

**2026-12-31: and so can the unreadable answer itself be missing.** A response
whose head says that its body cannot be read is counted at that head, before the
child has the whole answer. The stop can therefore end the child before it records
that answer too. The test through the built binary reads from the record that the
request was forwarded and counted, and why the session stopped, and not from what
the child wrote.

## Verification

The gateway's tests run it against a recording stand-in provider over plain
TCP, as spec 095's do, and assert what the stand-in received. The
`run_startup` test runs the built binary, whose debug-build gateway forwards
to a stand-in named by `STATECRAFT_TEST_GATEWAY_UPSTREAM`, answering the
child's request with a content-encoded body under a token limit.

```verify:cli
cargo test -p statecraft-home --locked --lib fail_closed_
cargo test -p statecraft-cli --locked --test run_startup fail_closed_
```
