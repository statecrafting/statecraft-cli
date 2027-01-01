---
id: "051-host-held-provider-credentials"
title: "The supervisor holds the provider token behind a loopback gateway; the child holds only a per-attempt token"
status: approved
implementation: complete
created: "2026-10-21"
summary: >
  Replaces spec 042's delivery of the operator's provider token in the
  child's environment with a loopback authentication gateway the supervisor
  owns. The child receives the gateway's address and a short-lived token
  minted for its attempt, through a 0600 file in the per-run configuration
  directory; the gateway checks that token and forwards with the real one,
  and revokes it when the attempt ends. The provider token never appears in
  the child's environment or files. Claude Code's honouring of a base-URL
  override with an OAuth token in print mode is measured, unconfined; the
  confined measurement is part of acceptance.
amends:
  - "004-execution-adapter"
  - "042-per-run-provider-configuration"
# The gateway and the per-attempt token live in statecraft-home (002); the
# route is the Claude Code adapter's and the single-endpoint network role is
# the boundary's (004); the outcome revokes the token in statecraft-cli (006).
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "004-execution-adapter"
  - "013-supervised-wire-witness"
  - "042-per-run-provider-configuration"
# `obligations` is spec-spine's own frontmatter field, used by approved specs
# such as 013, 014 and 018; `make gate` lints it with --fail-on-warn.
# Anchors keep the section number's dashes ("3-1-the-gateway" for "### 3.1
# The gateway"), the corpus convention: approved 041 uses
# "3-1-context-selection-and-provenance" and 047 on main "3-1-the-declaration".
# The anchor lint runs inside `make gate` with --fail-on-warn and reports 0
# warnings for every anchor below.
obligations:
  - id: "I-1"
    kind: invariant
    text: "For an unwitnessed confined attempt, the operator's provider token never appears in the child's environment, arguments, per-run directory or any file the attempt can read or leaves behind."
    anchor: "3-1-the-gateway"
  - id: "R-1"
    kind: requirement
    text: "Each attempt gets its own gateway token, written to a 0600 no-replace file in its per-run configuration directory and given to the provider only through the adapter's declared route, accepted by the gateway only for that attempt, and refused by it once the attempt has an outcome."
    anchor: "3-2-the-per-attempt-token"
  - id: "R-2"
    kind: requirement
    text: "The gateway listens on loopback only, forwards only to the provider authority its adapter names, and refuses any request without the attempt's token."
    anchor: "3-1-the-gateway"
  - id: "R-3"
    kind: requirement
    text: "A gateway that cannot start, or an adapter that cannot be routed through one, refuses the launch with exit 2; it never falls back to placing the provider token in the child's environment."
    anchor: "3-4-refusal-not-fallback"
  - id: "V-1"
    kind: verification
    text: "A scan of the child's environment, every file in its per-run directory and every file the attempt leaves finds no byte of the provider token; a request with a revoked or another attempt's token is refused by the gateway."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/provider_token.rs"
---

# 051: Host-held provider credentials

## 1. Purpose

Spec 042 section 3.2 rule 4 states the residual plainly: the provider token is
in the child's environment for the life of the attempt, and a child that means
to can send it anywhere its confinement lets it reach. The token outlives the
attempt and is the operator's, so leaking it leaks every future run. This spec
moves the token out of the child. The child gets something that works only
through a gateway the supervisor holds and only until its attempt ends, so a
leak is bounded to one attempt and to the one provider route.

**Drafts this one cites:** spec 047, the capability seam, on main as a draft since pull request 299. Each is cited by its proposed number so the reference survives ratification.

## 2. Territory

The gateway and the per-attempt token are the supervisor's: they live with
spec 042's token store in `statecraft-home`
(`crates/statecraft-home/src/provider_token.rs`) and its launch. The Claude
Code adapter names the variables its provider reads. `statecraft-cli` starts
and stops the gateway around an attempt. No new verb.

## 3. Behavior

### 3.1 The gateway

For each confined attempt the supervisor binds a gateway on a loopback port it
reserves, before the child starts. The gateway accepts plain HTTP from the
child, checks the per-attempt token, replaces it with the operator's token
read from spec 042's store, and forwards over TLS to the one provider
authority the adapter names (`api.anthropic.com:443` for Claude Code). It
forwards nothing else, holds no general proxy behaviour, and answers a request
without the attempt's token with 401 and no forward. The provider token is
held in the supervisor's memory only and is never written by the gateway.

### 3.2 The per-attempt token

The supervisor mints a random token per attempt and writes it to a file in
the attempt's per-run configuration directory (spec 042 section 3.1), mode
0600, created with no-replace. The adapter delivers the gateway's address and
that file to the provider. When the attempt has an outcome the gateway drops
the token, so a copy the child made is useless after its attempt ends.

For Claude Code, the measured route (section 5) is `ANTHROPIC_BASE_URL` set
to the gateway and `CLAUDE_CODE_OAUTH_TOKEN` set to the per-attempt token.
Spec 042 rule 2 forbids the operator's token in the environment; this spec
keeps that and puts only the per-attempt token there, which is exactly what a
leak can be allowed to carry. Whether Claude Code can read the token from the
file directly (a helper command, not the environment) is an implementation
measurement; if it can, the environment carries the file path instead.

### 3.3 Confinement

The child's network grant gains exactly the gateway's loopback endpoint, the
same kind of single reserved-endpoint grant spec 013 gives the witness
sidecar. The gateway runs in the supervisor, outside the child's confinement.

### 3.4 Refusal, not fallback

If the gateway cannot bind, cannot read the operator's token, or the adapter
declares no gateway route, the launch refuses with exit 2 and starts nothing.
No path places the operator's token in the child's environment instead: for
an unwitnessed attempt, spec 042 rule 2's delivery is withdrawn, not kept as a
fallback. A witnessed attempt keeps spec 042's delivery, as section 5
resolves, and its record says which delivery it used.

## 4. Out of scope

- Providers other than Claude Code; a second adapter declares its own route
  (spec 047).
- Rotating or refreshing the operator's token (spec 042 section 4 keeps it out
  of scope).
- Composition with spec 013's wire witness: a later amendment (section 5).

## 5. Resolved decisions

**2026-10-21: the precondition is measured, unconfined.** Claude Code 2.1.307,
`claude -p` on macOS with a fresh `CLAUDE_CONFIG_DIR`, `CLAUDE_CODE_OAUTH_TOKEN`
set to a sample token and `ANTHROPIC_BASE_URL` set to a loopback listener that
recorded header names only and answered 401. The listener received a
`HEAD /api/hello`, then `POST /v1/messages` twice, each with
`Authorization: Bearer` carrying exactly the sample token and
`anthropic-beta` including `oauth-2025-04-20`; no `x-api-key`. So an OAuth
token in print mode follows the base-URL override, and the gateway sees the
token it must swap. The same measurement under this product's confinement, on
macOS and Linux, is part of acceptance, and the gateway must answer the
`HEAD /api/hello` preflight.

**2026-10-31: a witnessed attempt keeps spec 042's delivery.** With both the
gateway and spec 013's witness, the child's traffic reaches the gateway in
plain HTTP and leaves it over TLS, so the two compose only if the gateway
routes through the sidecar and the capture sits between gateway and provider.
That composition is a later amendment to both specs; until it lands, a run
with `--witness` is delivered as 042 rule 2 delivers it, and its record says
so.

**2026-11-01: the gateway's wire behaviour.** It forwards one origin-form
request per connection, with `Connection: close` both ways, and answers 400
to `CONNECT`, an absolute or `//` target, or a body framed by both
`Content-Length` and `Transfer-Encoding`. It drops the child's `Host`,
`Authorization`, `x-api-key` and hop-by-hop headers and sets its own. It
answers the `HEAD /api/hello` preflight itself, 200 with the attempt's token
and 401 without, and forwards it nowhere. The attempt token is 32 bytes from
`/dev/urandom`, hex, prefixed `statecraft-attempt-`; it is written to
`gateway-token` in the per-run directory and also given in
`CLAUDE_CODE_OAUTH_TOKEN`, the measured route, until a helper-command route
is measured.

**2026-11-01: how the record and the outcome carry it.** The boundary record
names the gateway as `gatewayEndpoint`, never as a witness endpoint; the same
single-endpoint self-test probes run against it under their existing keys.
An authenticated record without `gatewayEndpoint` used spec 042's delivery.
The token is revoked when the attempt concludes, and the gateway stops when
the admission is dropped.

**2026-11-02: the TLS client is the one the hosted client already resolves.**
The gateway forwards over TLS (section 3.1) and the spec names no client. It
is `rustls` with the `ring` provider and the bundled `webpki-roots`, at the
versions and features spec 033's hosted client already resolves through
`ureq`, so the lockfile gains no package and no system trust store or native
TLS is linked. It landed as its own dependency change before the gateway,
because spec 044's guard keeps a dependency change out of a feature.

**2026-11-04: the measurement under confinement, on macOS and Linux.** The
owner authorized the live run on 2026-11-04. Each platform ran
`scripts/acceptance/managed-session.sh` from `main` at 9e6cfebd: the
preflight, then one `managed-startup` session through `run`, with the
operator's provisioned token copied into the fixture home. Claude Code
2.1.318 on both.

| Platform | Confinement | Result |
|---|---|---|
| macOS 26 (Apple silicon) | `seatbelt` | **ESTABLISHED**; outcome `completed`, two turns, `end_turn`; record names `gatewayEndpoint` `127.0.0.1:63388`; every self-test key true |
| Linux (Docker Desktop, kernel 7.0.14-linuxkit, `rust:1.96-bookworm`, container seccomp off) | `landlock-and-seccomp` | **ESTABLISHED**; outcome `completed`, two turns; record names `gatewayEndpoint` `127.0.0.1:45543`; every self-test key true |

On both, a scan of every file the fixture left found the token's bytes only
in the owner-only credential copy: the child held only its attempt token,
and the session completed, so the gateway swapped and forwarded it. With the
verification lines passing, the acceptance is met and `implementation` is
`complete`.

**2027-01-01: a closed gateway is shown by its own listener.** The tests of a dropped
gateway wait until nothing holds its state, which its acceptor holds together with the
listener. Its port shows nothing: another process can have it at once.

## Verification

Ratified by the owner on 2026-10-31. Acceptance is declared by the
implementing change, which will scan the child's environment, its per-run
directory and every file the attempt leaves for the provider token's bytes,
replay a request with a revoked token and with another attempt's token and see
both refused, refuse a launch whose gateway cannot bind, and repeat the
section 5 measurement under confinement on macOS and Linux.

```verify:cli
cargo test -p statecraft-home --locked --lib provider_token
cargo test -p statecraft-adapter-claude-code --locked --lib gateway
cargo test -p statecraft-cli --locked --test host_held_provider_credentials
cargo test -p statecraft-cli --locked --test per_run_provider_configuration
cargo test -p statecraft-cli --locked --test witness_admission
cargo test -p statecraft-cli --locked --test witness_endpoint
```

The first runs the gateway against a recording stand-in for the provider:
the operator's token replaces the attempt's, a missing, wrong, revoked or
other attempt's token is refused with nothing forwarded, and a gateway that
cannot bind writes nothing. The third admits real launches and scans the
child's environment, its per-run directory and every file left for the
token's bytes, and has a confined `curl` reach the gateway. The section 5
measurement under confinement needs the provider and is the owner's to run.
