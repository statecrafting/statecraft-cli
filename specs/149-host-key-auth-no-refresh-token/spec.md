---
id: "149-host-key-auth-no-refresh-token"
title: "Once the device grant binds a host, the host holds no refresh token of the person's and authenticates to the hub with its enrolled key"
status: draft
implementation: pending
created: "2026-12-12"
summary: >
  Amends spec 121. Spec 121's owner decision of 2026-12-09 (its former
  section 6 item 3) has the host worker hold the enrolling person's
  device-grant token, so the person's refresh token rests on the host. The
  platform's design 12 (agent delegation), adopted 2026-12-11, reverses that
  item: the device grant binds the host to the person once, and afterwards
  the host authenticates with its enrolled key and holds no refresh token of
  the person's. This spec states that change for host mode. The platform's
  spec 031, approved 2026-12-29, admits such calls on a host's own routes.
  Nothing is built before this spec is ratified.
amends:
  - "121-host-mode-and-hub-login"
depends_on:
  - "038-hosted-client"
  - "121-host-mode-and-hub-login"
  - "127-host-signing-key"
  - "150-host-request-and-commit-key"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Once login has bound the host to the person who completed the device grant, no refresh token of the person's and no other token of that grant is held on the host: none is in the host directory, in any other file of the product home, or in the worker's memory, and no host verb presents one or asks the issuer's token endpoint for another. A host logged in before this is built keeps and uses the tokens it has until the hub has admitted its key once (section 3.5), and no longer."
    anchor: "3-1-no-refresh-token-after-binding"
  - id: "R-2"
    kind: requirement
    text: "After the binding, the host makes its own calls to the hub (section 3.2's table) signed under `host.request` (spec 150) by its current key, with no `chain_digest`, no delegation and no token of a person's; a call the hub refuses is never made again with a token. Only a host of section 3.5 makes calls with a token, until its key is admitted once."
    anchor: "3-2-the-host-authenticates-with-its-enrolled-key"
  - id: "I-1"
    kind: invariant
    text: "Spec 121's relayed acts, signature rules, dispatch refusal, update path and host state are unchanged; the device grant and its checks stay spec 038's; this spec admits no delegated call, which is spec 154's."
    anchor: "3-4-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Against a loopback test cell: after host login no file under the host directory or the product home holds the bytes of any token of the grant, and the cell's token endpoint receives no refresh_token grant; each later call of section 3.2's table reaches the cell with a `host.request` signature by the host's current key, without `chain_digest` and without a bearer; each refusal of section 3.2 rule 4 has the effect stated there, and none is answered with a token. Login with a key the hub does not admit succeeds, names the key and what an owner has to do, and the worker sends the next signed heartbeat five minutes after the refused one. A host logged in before uses its tokens until a signed heartbeat is admitted; then they are revoked and deleted, and no later call carries a bearer."
    anchor: "verification"
    inputs:
      - "crates/statecraft-hosted/src/credential.rs"
      - "crates/statecraft-hosted/src/grant.rs"
---

# 149: No refresh token on a host after the device grant binds it

## 1. Purpose

Spec 121 section 5, entry "2026-12-09 (owner's decision): the worker holds
the enrolling person's token", closed its former section 6 item 3: the
worker's credential is the enrolling person's device-grant token, bound to
the host id. That token set includes a refresh token, held at rest in the
host directory for as long as the host stays logged in, and renewed under
spec 038 section 3.3 rule 3.

The platform's design 12 (agent delegation), adopted 2026-12-11,
statecrafting/statecraft #160 (894672d), reverses that item. Its section
"Host authentication after login" reads: the device grant binds the host to
the person once; afterwards the host authenticates with its enrolled key
and holds no refresh token of the person's. Its "Also ruled at
ratification" lists the reversal, and its "Effect on the corpus" leaves the
change to this repository, by an amending spec. This is that spec.

A refresh token at rest on a host is a credential of the person's that
any process of the same OS user can read (spec 127 section 3.2 rule 5's
residual). The host has a key of its own, so once the binding is made and
that key is admitted, the person's credential is not needed.

## 2. Territory

This spec establishes no file. The implementing change lands in
`crates/statecraft-cli/` (the `host` verbs and the worker) and
`crates/statecraft-hosted/` (the device grant's credential), declaring its
additive `extends` edges; a draft declares none.

## 3. Behavior

### 3.1 No refresh token after binding

1. The binding is spec 121 section 3.2 rule 4's: the hub binds the host id
   to the tenant and subject of the person who completed the device grant, at
   the first heartbeat. `host login` sends that heartbeat itself, with the
   access token, before it writes anything. It is made once per login. Only a
   person's sign-in binds a host; the host's key cannot.
2. Login then revokes the whole token set and forgets it. No token of it is
   ever written to disk (R-1). A binding that fails leaves the host logged
   out, with the tokens revoked (section 6 item 10).
3. Login then tries one heartbeat signed by the host's key, and says whether
   the hub admits it. When it does not, login still succeeds: the host is
   bound. It names the key id and says what is left to do: an owner of the
   tenant enrols the key for this host and allows its hub calls (section 3.2
   rule 3), or the root set enrols it. It also says that a wrong clock on this
   machine gets the same answer. Login does not wait for the owner.
   `--issuer-root` stays optional, as spec 121 section 3.2 rule 7 has it.
4. The host directory keeps the binding's public facts only: origin, tenant,
   subject, host id and key id.
5. Spec 038 section 3.3 rule 2 (never disclosed) still holds for every
   token the device grant returns, for as long as login holds it.

### 3.2 The host authenticates with its enrolled key

1. The calls are these, each for this host's own id:

   | Call | Route |
   |---|---|
   | heartbeat, after the first | `POST /api/hub/hosts/{hostId}/heartbeat` |
   | acknowledge a delivery | `POST /api/hub/hosts/{hostId}/deliveries/{deliveryId}/ack` |
   | retire | `POST /api/hub/hosts/{hostId}/retire` |
   | publish, resolve or withdraw an inbox item | `POST /api/hub/items` |
   | read the items it published | `GET /api/hub/items/published` |
   | report what moved (spec 129 section 3.3): a run landed, a ready set, a spec approved | `POST /api/hub/moves` |
2. Each is signed with the host's current key (spec 127) under
   `host.request`, in spec 150's header. `chain_digest` is absent: it belongs
   to a delegated call, and the hub refuses one without its chain.
3. The hub admits the call (platform 031) only when the key is enrolled for
   this host id, in one of two ways, and is not revoked:
   - the root set enrols it; or
   - an owner of the tenant enrolled it by an act, and allowed its hub calls by
     a second act of their own, `host.hub-allow`. Both are confirmed by
     passkey. The permission ends with the key's window or its revocation.

   The host cannot tell from its own files which of the two holds, or whether
   either does. The hub's answer tells it.
4. What a refusal means:

   | Answer | The worker |
   |---|---|
   | `host-request-invalid` | the key is not admitted, or the host's clock is wrong: it shows `host-key-refused` in `host status`, with the key id and what login says of it (section 3.1 rule 3), and sends one signed heartbeat every five minutes until one is admitted. It makes no other call signed by its key until then; a host of section 3.5 goes on with its tokens |
   | `host-request-replay-capacity` | tries again with its capped backoff |
   | `principal-suspended`, `principal-revoked`, `role-not-held` (`403`) | the person who registered the host may not use the hub now: it reports the word and tries again with its capped backoff. A new key would not help |
   | `404` | the hub does not hold this host: it stops, and `host status` says that a person has to log in on this host again |
   | `host-request-malformed`, `body-too-large` | a defect of the request: it stops and reports the word |

   No refusal is answered with a token. The effects of the rows other than the
   first are a proposal: section 6 item 11.
5. A new key from `host key rotate` is admitted only once it is enrolled, and
   allowed where an act enrolled it. The retired key's seed is gone (spec 127
   section 3.5), so a host with no tokens is silent to the hub until then, and
   rule 4's first row holds.

### 3.3 What this changes in spec 121

- Section 3.2 rule 4: login makes the first heartbeat.
- R-1 and section 3.3 rule 1: the host holds no token after the binding.
- Section 3.3 rule 2: nothing is renewed, except on a host of section 3.5.
- Section 3.2 rule 5 (`host logout`): retire is a key-signed request, which the
  hub also admits when the person is suspended or revoked. There is no token
  to revoke. When the hub does not admit the key, logout says that the host is
  still listed and that the person can retire it on the hosts page, and
  deletes the binding all the same.
- Section 5, entry "2026-12-09 (owner's decision): the worker holds the
  enrolling person's token", and section 6 item 3 are reversed, as design
  12 rules. Spec 121's text is not edited by this spec.

### 3.4 What does not change

Spec 121 sections 3.4 to 3.13 apart from what section 3.3 names: the
worker's shape, the host state, the closed set of relayed acts and their
signature rules, the dispatch refusal and the update path. The device
grant, discovery and the token checks stay spec 038's. Spec 127's key
custody and its run-record signing are unchanged. A call under a delegation is
spec 154's, and this spec admits none.

### 3.5 A host logged in before this is built

Such a host is bound already, and holds the person's tokens.

1. The new worker goes on with them, under spec 121 section 3.3 as it was,
   renewal included. At its start, and every five minutes from then on, it also
   sends one heartbeat signed by the host's key and without a bearer.
2. When the hub admits one, the worker makes every later call by section 3.2,
   revokes the tokens and deletes them. It deletes them also when the cell does
   not confirm the revocation, and says so, as spec 038 section 3.3 rule 4 has
   it for logout. From then on R-1 holds on that host, and no later refusal
   brings a token back.
3. Until then `host status` says that the host still holds the person's tokens,
   and names the key id and what an owner has to do. No update makes such a host
   silent.
4. A new `host login` on it goes by section 3.1, and `host logout` before the
   key is admitted revokes and deletes the tokens as spec 121 has it.

## 4. Out of scope

- The `host.request` domain, its signed bytes and its replay window (cli
  spec 150).
- How the hub checks the key and the acts (platform 031).
- Delegation chains, the GitHub projection, and `via` (design 12; other
  amending specs).
- A project's spec 038 credential: `hosted login` keeps its refresh token
  as spec 038 states.

## 5. Resolved decisions

**2026-12-11 (owner, when the platform adopted its design 12): spec 121
item 3 is reversed.** The platform's design 12 (agent delegation), adopted
2026-12-11 in statecrafting/statecraft #160 (894672d), rules in that
platform PR's own section on the design's adoption that the
device grant binds the host once; afterwards the host authenticates with
its enrolled key and holds no refresh token of the person's.

**2026-12-16: the host's hub calls follow the platform's caller classes.**
Platform 008 B-3, as amended by 017 B-7, admits a host route for two
callers only: a bearer token of a `submitter` principal, or a request
under a delegation whose Execution block names the host, signed under
`host.request` and checked as 017 B-2 states, the tenant from the Root.
The platform checks no binding of the host id beyond that block. R-2,
section 3.2 and V-1 state the key-signed call as that second caller,
blocked until G-09's acceptance contract and platform 020 is complete (017
B-3, 020 B-8). The cell's word for a key it does not accept is
`host-request-invalid` (017 section 3.2). Platform 020 B-8 is cited as
approved and pending merge in statecrafting/statecraft #184. What a bound
host does outside
a delegation is item 6.

**2026-12-23: brought up to date; no requirement changed but what the block
waits on.** Spec 150 is complete. Platform 020 is complete, and its 026 is
ratified without lifting the block. Host login in its 2026-12-09 form shipped
in v0.2.0, so item 5 no longer says it is never built. The platform now has
more words than `host-request-invalid` for a refused request (017 section
3.2), and item 4 tells them apart.

**2026-12-25 (owner's decision, "go with all your recommendations").** Items 1 to 6
of section 6 as recommended. By item 6 this spec is built, and is put to the
owner for ratification, only after the platform's amendment that admits a
request signed by the host's key on that host's own routes. It stays a draft.
The answers were:

| Item | Answer |
|---|---|
| 1, when the refresh token goes | login makes the binding itself, with the access token, and never writes the refresh token |
| 2, the access token | the whole token set goes at the binding; only public facts stay |
| 3, a key the cell cannot yet trust | login refuses `host-key-unenrolled` unless the root set of `--issuer-root` enrols the key |
| 4, the cell refuses the key later | on `host-request-invalid` the worker stops and `host status` says `host-key-refused`; it never falls back to the person |
| 5, build order | host login stays as it shipped in v0.2.0 until this is built |
| 6, calls outside a delegation | the platform is asked to admit them; this is built only after that |

**2027-01-01: written again to platform 031, which answers item 6.** It was
approved on 2026-12-29 and admits a host's own calls by its key, with no
delegation. This replaces the entry of 2026-12-16, by which such a call needed
one. Sections 3.1 to 3.3, R-1, R-2, I-1 and V-1 now say so and take in the
answers to items 1, 2 and 4, as far as item 7 below does not ask again. Platform
031 also admits a key that an owner's acts enrol and allow, which answer 3 does
not know: item 7. Proposed here and not decided before: that login leaves the
host logged out when the binding fails, and the effects in section 3.2 rule 4
other than that of `host-request-invalid`. Nothing is built and the spec stays
a draft.

**2027-01-01 (owner's decision, "all decisions as recommended").** Items 7 to 9 of
section 6 as recommended. The answers settle the choices and do not ratify the
draft.

| Item | Answer |
|---|---|
| 7, a key that is not admitted yet | login binds the host, tries one signed heartbeat, and names the key and what an owner has to do; the worker shows `host-key-refused` and tries again every five minutes; `--issuer-root` stays optional. This replaces answer 3, and answer 4 where that has the worker stop |
| 8, a host logged in before this is built | the worker uses its tokens until its key is admitted once, then revokes and deletes them |
| 9, the "moved" lines | the platform is asked to admit `POST /api/hub/moves` for the host's own key, and section 3.2's table gains the row |

An owner's act can enrol a key only for a host that is registered, and login is
what registers it. So on that way no key is admitted before login, and answer 3
would have refused every such host. The platform's 031 now names the moves route.

Sections 3.1, 3.2 and 3.5, R-1, R-2 and V-1 say so. Three details are this text's
own: a host whose key is refused makes no call signed by it but the heartbeat; a host
of section 3.5 tries its key at the same five minutes; and its tokens are deleted even when the
revocation is not confirmed.

## 6. Open for the owner

Items 1 to 9 are answered (section 5). Two are proposals of this text that no
answer covers. The ratification of this spec approves them as they stand.

10. **A login whose binding fails** (section 3.1 rule 2). The hub refuses the first
    heartbeat, or does not answer it.
    - (a) The tokens are revoked, nothing is stored, and the host is logged out.
      Cost: after a short outage of the hub the person signs in once more.
    - (b) Login keeps the tokens and the worker makes the binding later. Cost: the
      person's tokens rest on the host for as long as the hub does not answer, which
      R-1 is to end.
    - Recommended: (a), as written.
11. **What the worker does on the other refusals** (section 3.2 rule 4).
    - (a) As the table has it: it goes on trying where time or a person's act can
      cure the refusal (too many requests; the person suspended, revoked or without
      the role), and stops where it cannot (the hub does not hold the host; a
      defect of the request). Cost: the host of a person who was revoked for good
      goes on asking, at the longest backoff, until somebody stops it.
    - (b) It stops at every one of them. Cost: after a short suspension somebody has
      to go to each machine and start the worker.
    - Recommended: (a), as written.

## Verification

Against a loopback test cell: after login no file holds a token's bytes and the
token endpoint sees no refresh grant; each call of section 3.2's table is signed
under `host.request` by the host's current key and carries neither a bearer nor a
`chain_digest`; each refusal of section 3.2 rule 4 has its stated effect, and none
is answered with a token. A login with a key that is not admitted succeeds and names
the key, and the next signed heartbeat comes after five minutes. A host logged in
before uses its tokens until a signed heartbeat is admitted, and holds none after it.

Each line is one command.

```verify:cli
cargo test -p statecraft-cli --locked --test host_login
cargo test -p statecraft-hosted --locked --test host_credential
```
