---
id: "098-gateway-body-caps-and-no-redirects"
title: "The provider gateway caps a request body and follows no redirect, and every hook payload the supervisor reads has a stated bound"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 015, 051 and 080. Spec 051's gateway bounds a request's head
  and its lines but relays a request body of any declared length, and spec
  051 says nothing of a body's size or of a redirect. The hook files the
  supervisor reads from inside the confinement are bounded in code, but only
  one bound is stated in a spec, and only as "a fixed bound". This spec
  states each bound as a requirement. The gateway refuses a request body
  over 128 MiB with 413 and forwards none of it. It relays a provider's 3xx
  to the child unchanged and never follows one itself, which the code
  already does. The held call, the recorded input and the gate log keep the
  bounds the code already holds, now as requirements.
amends:
  - "015-managed-session-evidence"
  - "051-host-held-provider-credentials"
  - "080-work-order-and-questions"
depends_on:
  - "015-managed-session-evidence"
  - "051-host-held-provider-credentials"
  - "080-work-order-and-questions"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "The gateway refuses a request whose declared Content-Length exceeds 128 MiB with 413 before it opens a provider connection, and ends a chunked body that passes 128 MiB without forwarding its last chunk, answering 413; in neither case does the provider receive a complete request."
    anchor: "3-1-the-request-body"
  - id: "I-1"
    kind: invariant
    text: "The gateway never follows a redirect: each child request causes at most one provider request, to the route's one authority, and a 3xx response is relayed to the child as the provider sent it."
    anchor: "3-3-no-redirect-is-followed"
  - id: "R-2"
    kind: requirement
    text: "The supervisor reads a held call up to 4 MiB and denies a longer one as a defect, records at most 64 KiB of a call's input while digesting all of it, and reads at most 64 KiB of a gate log, recording that it was truncated when it was."
    anchor: "3-4-hook-payloads-the-supervisor-reads"
  - id: "V-1"
    kind: verification
    text: "Against a recording stand-in provider, a declared body over the cap is answered 413 with no connection made, a chunked body over the cap is answered 413 and the stand-in receives no terminating chunk, a body at the cap is forwarded whole, and a 301 or 307 is relayed with its Location while the stand-in sees one request."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/provider_token/gateway.rs"
---

# 098: Gateway body caps, no redirects, and bounded hook payloads

## 1. Purpose

Spec 051's gateway takes bytes from a child that may be hostile and hands
them to the provider under the operator's token. Its section 5 (2026-11-01)
states the wire rules it holds, and the code holds more: a request head of
at most 64 KiB and head or chunk-size lines of at most 8 KiB
(`crates/statecraft-home/src/provider_token/gateway.rs:40`, `:43`), and an
idle bound of 60 seconds on the child and 600 on the provider (`:46`,
`:51`).

Two things are not stated anywhere. A request **body** is relayed to
whatever length it declares: `Framing::Length(n)` copies `n` bytes for any
`u64` (`:584`), and a chunked body is copied chunk by chunk until its last
(`relay_body`, `:581`). A child can therefore make the supervisor stream an
unbounded body to the provider under the operator's token. Whether the
gateway may **follow a redirect** is not stated either. It does not follow
one: `serve` (`:642`) makes one provider connection per child request, and
`relay_response` (`:621`) copies the provider's head and body back. Nothing
requires that it stays that way.

The hook files the supervisor reads from the child's side of the boundary
are bounded in code, by constants no spec names except one, which spec 080
section 3.4 calls "a fixed bound". A bound that is not stated can be raised
by a refactor without anyone deciding to.

## 2. Territory

`crates/statecraft-home/` (spec 002's): the gateway's body cap, and the
constants of section 3.4, which stay where they are. This spec declares no
`extends` edge while it is a draft, because the coupling step refuses a
changed path a draft spec owns. The implementing change, after
ratification, declares one additive edge on that directory.

## 3. Behavior

### 3.1 The request body

The gateway's body cap is **128 MiB** (134,217,728 bytes), counted in body
bytes after chunk framing is removed.

- **Declared length.** A request whose `Content-Length` exceeds the cap is
  answered `413 Content Too Large`, with `Content-Length: 0` and
  `Connection: close`, as the gateway answers every refusal. The answer is
  given after the token check and before a provider connection is opened,
  so nothing is forwarded and the body is not read.
- **Chunked.** The size is known only as chunks arrive, and the gateway has
  already sent the head upstream. When the next chunk would take the body
  past the cap, the gateway closes the provider connection without sending
  that chunk or the terminating zero-size chunk, so the provider never
  receives a complete request, and answers the child `413` as above. The
  response is read only after the body is sent (`serve`), so no provider
  byte has reached the child at that point.
- A request without the attempt's token is refused `401` before its body is
  considered, as today.

The cap is set above any request the provider accepts, so it never refuses
a request the provider would have served. The provider's published request
limit is not restated here; the implementing change confirms it against the
provider's documentation and records the figure in section 5. A cap below it
is a defect.

### 3.2 The response

A response body is not capped. The gateway relays it as it arrives and
never holds it whole (`io::copy` at `:636`), so its size costs the
supervisor no memory, and a long streamed response is the provider working
normally. It is bounded in time by the 600-second idle bound on the
provider and by the attempt's budget (spec 080 section 3.7). What the
gateway reads from a response, if a later spec has it read anything, is
bounded by that spec.

### 3.3 No redirect is followed

The gateway is not an HTTP client that resolves responses. It never follows
a redirect: each request from the child causes at most one provider request,
to the one authority the route names, and a `3xx` response is relayed to the
child as the provider sent it, `Location` included. This is already true.

Relaying is chosen over refusing. Following would let a provider response
choose where the next request goes while the gateway attaches the operator's
token, which spec 051 R-2 forbids. Refusing a `3xx` with `502` would hide the
provider's own answer from the session and from the record. Relaying is safe
because of what the child can reach: its network grant is the gateway's
endpoint alone (spec 051 section 3.3). A `Location` naming another host is
unreachable from inside the confinement, and a relative one or one naming
the gateway comes back through the gateway and is checked and forwarded as
any other request.

### 3.4 Hook payloads the supervisor reads

Each file below is written from inside the confinement and read by the
supervisor through a held directory, never through a link
(`read_child_file`, `crates/statecraft-home/src/launch.rs`). Each bound is
already held by the code named, and this spec makes it a requirement.

| Payload | Bound | Past the bound | Code |
|---|---|---|---|
| A held call (spec 080 section 3.4) | 4 MiB | Not judged: recorded as a defect and denied, as an unbindable call is | `CALL_LIMIT`, `crates/statecraft-home/src/question.rs:62` |
| A held call's input in the question record | 64 KiB recorded | The rest is not recorded and the record says the input was truncated; the digest covers the whole input | `INPUT_LIMIT`, `crates/statecraft-run/src/question.rs:57` |
| The gate log (spec 015 section 3.37 rule 2; spec 080 section 3.5's `answer-delivered`) | 64 KiB read | The rest is not read; the launch records that the log was truncated | `GATE_LOG_LIMIT`, `crates/statecraft-home/src/launch.rs:73` |

Raising a bound is an amendment to this spec.

### 3.5 The amended specs

- **Spec 051 section 3.1**: the gateway refuses a body over the cap as
  section 3.1 says, and follows no redirect, as section 3.3 says. Its 2026-11-01
  wire rules are otherwise unchanged.
- **Spec 080 section 3.4**: "a fixed bound" is 64 KiB of recorded input,
  and a held call is read up to 4 MiB.
- **Spec 015 section 3.37**: the gate log is read up to 64 KiB, and a
  truncated read is recorded as truncated.

No acceptance command of the amended specs is replaced, so this spec
declares no `amends_verification`.

## 4. Out of scope

- The provider event stream on the child's standard output. It is bounded
  in code (1 MiB a line, 64 MiB in all,
  `crates/statecraft-adapter/src/supervisor.rs:370`) and is spec 004's, not
  a hook payload.
- The settings file read back after a startup capture (1 MiB,
  `crates/statecraft-home/src/capture.rs:36`), which is spec 002 section
  3.30's.
- A rate limit on requests, and a cap on the number of requests in an
  attempt (spec 095 limits tokens, not requests).
- The witness sidecar's own protocol limits, which are spec 013's.

## 5. Resolved decisions

**2026-12-04: the cap is above the provider's limit.** The cap guards against an unbounded upload under the
operator's token, not against large prompts, so it is set above what the
provider accepts and never below. The figure the drafting chose, 32 MiB,
was a round number above the provider request limit it remembered; the limit
was not measured in this repository, so section 3.1 makes the implementing
change confirm it. The 2026-12-05 entry replaces the figure.

**2026-12-04: a chunked overflow ends the upstream request incomplete.**
Buffering the whole body before forwarding would bound it cleanly, but it
would hold up to 128 MiB per connection in memory and delay every request.
Withholding the terminating chunk means the provider never acts on a
truncated request.

**2026-12-04: the redirect rule is stated although it already holds.** It
is a security property of the gateway, not an accident of
`relay_response`. Stating it makes a change that adds following an
amendment instead of a refactor.

**2026-12-05: 128 MiB, measured.** The provider's errors page ("Request size
limits", https://platform.claude.com/docs/en/api/errors, fetched
2026-12-05) gives the Messages API a maximum request size of 128 MB, which
is the endpoint the gateway's route serves. The 2026-12-04 figure of 32 MiB
came from memory and is below that limit, which section 3.1 of this spec
calls a defect while requiring the implementing change to check the limit
and record it here. The cap is therefore 128 MiB (134,217,728 bytes), at or
above the published 128 MB whichever unit it is read in. A body of exactly
the cap is forwarded; only a body over it is refused. The correction was
decided under the owner's delegation; nothing else this spec requires
changed.

## Verification

Each line is one command, and each names a test the implementing
change added.

```verify:cli
cargo test -p statecraft-home --locked --lib provider_token::gateway::tests::a_body_over_the_cap
cargo test -p statecraft-home --locked --lib provider_token::gateway::tests::a_redirect_is_relayed
cargo test -p statecraft-home --locked --lib question::tests::each_hook_payload_has_its_stated_bound
```
