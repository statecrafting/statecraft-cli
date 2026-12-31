---
id: "213-localhost-cell"
title: "A cell on this computer may be named localhost"
status: approved
implementation: in-progress
created: "2026-12-31"
summary: >
  Amends specs 038, 121 and 182. A cell over plain http is admitted only by a
  literal loopback address. A browser lets a passkey be made for the name
  localhost and for no address, so a cell on the operator's own computer, whose
  sign-in uses passkeys, has an origin this product refuses. This admits
  http://localhost, always connected to this computer itself: the name is never
  looked up, and no proxy stands between. No other name gains anything.
amends:
  - "038-hosted-client"
  - "121-host-mode-and-hub-login"
  - "182-session-events"
extends:
  # The origin rule, and where the client connects.
  - { spec: "038-hosted-client", unit: { kind: directory, path: "crates/statecraft-hosted/" }, nature: additive }
  # The program's suites against a cell.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "038-hosted-client"
  - "121-host-mode-and-hub-login"
  - "182-session-events"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Plain http is admitted for a cell whose host is exactly localhost, 127.0.0.1 or [::1], with or without a port, and for no other host; https is admitted as before."
    anchor: "3-1-the-origins-admitted"
  - id: "R-2"
    kind: requirement
    text: "A request to a plain http cell connects to a loopback address of this computer: localhost is never looked up, whatever the system's resolver or hosts file says of it, and no proxy the environment names is used."
    anchor: "3-2-where-the-connection-goes"
  - id: "I-1"
    kind: invariant
    text: "The origin stays the text the operator named: the issuer, the resource identifier, the endpoints and the held credential of http://localhost are its own, and none of them is taken for those of 127.0.0.1, [::1] or https://localhost."
    anchor: "3-3-one-origin-one-cell"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.4's table gives the result that row names."
    anchor: "3-4-scenarios"
    inputs:
      - "crates/statecraft-hosted/src/origin.rs"
      - "crates/statecraft-hosted/src/http.rs"
      - "crates/statecraft-hosted/src/loopback.rs"
      - "crates/statecraft-hosted/tests/direct.rs"
---

# 213: A cell on this computer may be named localhost

## 1. Purpose

Spec 038 section 5 admits plain `http` for `127.0.0.1` and `[::1]` only, and
specs 121 and 182 repeat it for a hub and for aicortex. A cell run on the
operator's own computer signs people in with passkeys. A browser makes a passkey
for the name `localhost` and refuses one for an address. So such a cell has the
origin `http://localhost:<port>`, and no host can join it.

The reason for the rule was that the request never leaves the computer. A name
does not promise that: a resolver can send it anywhere. This spec admits the one
name, and makes the promise part of the rule.

## 2. Territory

The origin rule and the HTTP client in `crates/statecraft-hosted/`. No unit is
claimed. The change that builds this adds the `extends` edge it needs.

## 3. Behavior

### 3.1 The origins admitted

This adds to spec 038 section 3.1 rule 1, and replaces the sentence on plain
`http` in spec 121 section 3.1 rule 1 and in spec 182's row for `origin`:

> Plain `http` is admitted for the host `localhost`, `127.0.0.1` or `[::1]`, and
> for no other. The connection then goes to this computer itself.

The host is compared whole, letter case aside. `localhost.`, `a.localhost`,
`localhost.example` and another address of this computer are refused, as before.
Everything else in those rules stands: no path, no userinfo, never inferred.

### 3.2 Where the connection goes

A request to a plain `http` cell connects to a loopback address of this computer
and to nothing else:

1. `localhost` is not looked up. The client connects to `127.0.0.1` and, where
   nothing accepts there, to `[::1]`, on the origin's port. What the resolver or
   the hosts file says of the name changes nothing.
2. A literal address is that address.
3. A proxy that the environment names is used for none of the three hosts.
   A proxy would receive the request unencrypted, and `localhost` would mean the
   proxy's own computer.

An `https` cell, `https://localhost` among them, is not under this section: it is
looked up, a proxy may carry it, and its certificate is checked.

This does not say who answers. Any program on this computer can listen on a
port, as with `127.0.0.1` today. The operator names the port.

### 3.3 One origin, one cell

The origin is kept as written, in lower case. The issuer must be
`http://localhost:<port>/auth/v1/`, the resource identifier the origin, and every
endpoint must be on it (spec 038 section 3.1 rule 2). A credential held for
`http://localhost:<port>` is not used for `http://127.0.0.1:<port>`, and the
reverse, though one program may answer both. The `Host` header names `localhost`.

### 3.4 Scenarios

| Case | Required result |
|---|---|
| `http://localhost`, `http://localhost:9000`, `http://LOCALHOST:9000/` | Admitted; the last is `http://localhost:9000` |
| `http://127.0.0.1:9000`, `http://[::1]:9000`, any `https` origin | As before |
| `http://localhost.:9000`, `http://a.localhost`, `http://localhost.example`, `http://127.0.0.2`, `http://cell.example` | Refused, as before |
| `http://localhost` with a path or userinfo | Refused, as before |
| A cell at `http://localhost:<port>` that listens on `127.0.0.1` only | Reached; `Host` is `localhost:<port>` |
| The same, listening on `[::1]` only | Reached |
| Nothing listens on either | The request fails as a refused connection; nothing else is tried |
| The request for `localhost` | No name is looked up |
| The environment names a proxy, for each of the three hosts | The cell is reached; the proxy receives nothing |
| The environment names a proxy, for an `https` cell | The proxy may carry it |
| A credential held for `http://localhost:<port>`; a verb for `http://127.0.0.1:<port>` | No credential is found |
| A cell named `http://localhost:<port>` that states the issuer of `127.0.0.1` | Refused before any grant |

## 4. Out of scope

- A certificate authority of the operator's own for an `https` cell.
- Another name or address of this computer or its network, a container's name
  among them.
- Spec 124's local server, which keeps refusing `localhost`.

## 5. Resolved decisions

**2026-12-31 (owner's decision).** A cell at `localhost` may be reached without
encryption, always on this computer itself.

**2026-12-31: the client holds the rule too.** The origin rule refuses every
other plain `http` host before a request is made. The client's plain `http` side
knows the three hosts only, and its `https` side sends nothing unencrypted, so
an address that reached it another way is refused as well.

**2026-12-31: that no name is looked up is tested at the resolver.** The plain
`http` client has one resolver. It answers from fixed addresses, and refuses a
name it does not hold.

## Verification

```verify:cli
cargo test -p statecraft-hosted --locked
```
