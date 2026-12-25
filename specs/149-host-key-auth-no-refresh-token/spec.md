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
  the person's. This spec states that change for host mode. Nothing is built
  before it is ratified.
amends:
  - "121-host-mode-and-hub-login"
depends_on:
  - "038-hosted-client"
  - "121-host-mode-and-hub-login"
  - "127-host-signing-key"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Once the device grant has bound the host to the person (spec 121 section 3.2 rule 4), no refresh token of the person's is held on the host: none is in the host credential, in any other file of the host directory or the product home, or in the worker's memory, and no host verb presents one at the issuer's token endpoint."
    anchor: "3-1-no-refresh-token-after-binding"
  - id: "R-2"
    kind: requirement
    text: "After the binding, a hub request the host signs with its current key, enrolled under the owner root by spec 127, is one the platform admits only under a delegation whose Execution block names this host (platform 017 B-7), signed under `host.request`; no such request carries a refresh token of the person's, and a request the cell refuses on the key is never retried with a token."
    anchor: "3-2-the-host-authenticates-with-its-enrolled-key"
  - id: "I-1"
    kind: invariant
    text: "Spec 121's relayed acts, signature rules, dispatch refusal, update path and host state are unchanged; the device grant and its checks stay spec 038's; this spec admits no delegated submission or key-signed hub call, which wait until platform 026, the acceptance contract for delegation (G-09), lifts DELEGATION_ADMITTED."
    anchor: "3-4-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Against a loopback test cell: after host login and the binding, no file under the host directory or the product home holds the refresh token's bytes and the test cell's token endpoint receives no refresh_token grant from the host; each later hub request the host makes under a delegation reaches the test cell signed under `host.request` by the enrolled host key named in the Execution block and carries no refresh token; a request the test cell refuses on the key is not retried with a token."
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
residual). The host's own key already exists for that host, under the
owner root's enrolment, so the person's credential is not needed once the
binding is made.

## 2. Territory

This spec establishes no file. The implementing change lands in
`crates/statecraft-cli/` (the `host` verbs and the worker) and
`crates/statecraft-hosted/` (the device grant's credential), declaring its
additive `extends` edges; a draft declares none.

## 3. Behavior

### 3.1 No refresh token after binding

1. The binding is spec 121 section 3.2 rule 4's: the hub binds the host id
   to the tenant and subject of the person who completed the device grant.
   It is made once per login.
2. From the binding on, the host holds no refresh token of the person's,
   in any file or in memory, and no host verb presents one (R-1). When
   between the grant and the binding the refresh token exists is section 6
   item 1.
3. Spec 038 section 3.3 rule 2 (never disclosed) still holds for every
   token the device grant returns, for as long as the host holds it.

### 3.2 The host authenticates with its enrolled key

1. After the binding, a hub request the host signs is signed with its
   current key from spec 127, which the owner root enrolled for this host
   id in a root set of version 3 (R-2). The signing domain and its bytes
   are the `host.request` domain that design 12 has an amending spec add
   to spec 127's closed list (cli spec 150, approved and complete).
2. The platform admits a key-signed request on a hub route only as one
   caller class: a request under a delegation whose Execution block names
   the host the route touches, the delegating human holding
   `tenant(submitter)` and the tenant resolved from the Root, never from
   the request (platform 017 B-7, amending 008 B-3). The cell checks the
   `host.request` signature against the root set's host enrolments,
   refuses a revoked host, and checks the replay window and nonce (017
   B-2); every check is the platform's. Outside a delegation a host route
   admits only a bearer token of a `submitter` principal (008 B-3); how a
   bound host makes those calls is section 6 item 6.
3. A request the cell refuses on the key is never retried with a token of
   the person's.
4. Nothing presenting a delegation is admitted until platform 026, G-09's
   acceptance contract, lifts `DELEGATION_ADMITTED`. It is ratified and has
   not lifted it; platform 020 is complete.

### 3.3 What this changes in spec 121

- R-1 and section 3.3 rule 1: the host credential no longer holds the
  person's refresh token after the binding.
- Section 3.3 rule 2: renewal under spec 038 section 3.3 rule 3 does not
  apply after the binding; nothing is renewed.
- Section 3.2 rule 5 (`host logout`): retire is a key-signed request;
  what, if anything, is left to revoke is section 6 item 2.
- Section 5, entry "2026-12-09 (owner's decision): the worker holds the
  enrolling person's token", and section 6 item 3 are reversed, as design
  12 rules. Spec 121's text is not edited by this spec.

### 3.4 What does not change

Spec 121 sections 3.4 to 3.13 apart from what section 3.3 names: the
worker's shape, the host state, the closed set of relayed acts and their
signature rules, the dispatch refusal and the update path. The device
grant, discovery and the token checks stay spec 038's. Spec 127's key
custody and its run-record signing are unchanged. No delegated submission
is admitted by this spec: the platform keeps the non-human block until its
026 lifts it (section 3.2 rule 4).

## 4. Out of scope

- The `host.request` domain, its signed bytes and its replay window (cli
  spec 150).
- The cell's routes that accept a key-signed host request, and its binding
  record (platform draft 008).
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

## 6. Open for the owner

Items 1 to 6 are answered in section 5 and kept as written. Ratification waits for
the platform's amendment (item 6).

1. **When the refresh token goes.** Spec 121 section 3.2 rule 4 has login
   send nothing beyond the grant, so the refresh token would rest on disk
   until `host run`'s first heartbeat binds the host. Recommendation: login
   makes the binding itself, with the access token, before it writes
   anything, and never writes the refresh token; consequence: rule 4 is
   amended, and the refresh token never reaches the host directory.
2. **The access token.** Design 12 names only the refresh token.
   Recommendation: the whole device-grant token set is revoked and
   deleted at the binding, and the host directory keeps only the binding's
   public facts (origin, tenant, subject, host id, key id); consequence:
   `host logout` retires by a key-signed request and has no token to
   revoke. Platform 008 B-3 still admits only a bearer token on a host
   route outside a delegation, so revoking the access token too depends
   on item 6.
3. **A key the cell cannot yet trust.** Without an enrolled key the host
   cannot authenticate once the token is gone. Recommendation: `host login`
   refuses `host-key-unenrolled`, before the grant starts, unless a current
   host key exists and the root set named by `--issuer-root` (version 3)
   enrols it for this host id; consequence: `--issuer-root` becomes
   required for login, and the owner signs the host's enrolment before the
   host logs in.
4. **The cell refuses the key later** (rotation not yet enrolled, or a
   revocation). The cell answers `host-request-invalid` (platform 017
   section 3.2) for a bad signature, an unenrolled or revoked key, and a
   request outside the replay window or repeating a nonce. Its other words
   are not about the key: `host-request-replay-capacity` is tried again
   later, and `host-request-malformed` and `body-too-large` are defects of
   the request. Recommendation, for `host-request-invalid`: the worker stops, `host status` reports the
   CLI-local word `host-key-refused` beside the cell's word, and recovery
   is an enrolment of the current key or a new `host login`;
   `host-key-refused` never goes on the wire; consequence: a host with a
   lapsed enrolment goes silent to the hub rather than falling back to
   the person.
5. **Build order.** Host login in its 2026-12-09 form is built and shipped in
   v0.2.0, and the worker renews with the person's token
   (`crates/statecraft-host/src/worker.rs`). Recommendation: leave it as it
   is, replace it when this spec is built, and advise nobody to depend on
   host mode before then; consequence: until then a logged-in host holds the
   refresh token section 1 describes. Building this spec waits on item 6.
6. **A bound host outside a delegation.** Platform 008 B-3 admits only a
   bearer token of a `submitter` principal on the host routes (heartbeat,
   ack), 008 B-4 admits only the registrant's or an `owner`'s session or
   bearer on retire, and 017 B-7 admits a key-signed request only under a
   delegation naming the host. With no refresh token (R-1) and no
   delegation, a bound host has no admitted way to heartbeat, ack or
   retire once its access token expires. Options: (a) ask the platform to
   amend 008 B-3 and B-4 so a `host.request` signed by the host key
   enrolled for the host id that 008 B-6 registered is admitted on that
   host's own routes, which 008's 2026-12-05 entry already anticipates
   for directives and retirement; (b) keep the device grant's access
   token, never its refresh token, for those routes, the host going
   silent when it expires until a new `host login`. Recommendation: (a),
   with this spec built only after that amendment (item 5); consequence:
   R-2 covers delegated calls until then, and the platform gains a
   per-host caller class it does not have today.

## Verification

Against a loopback test cell: after login and the binding no file holds the
refresh token's bytes and the token endpoint sees no refresh grant; each
later hub request under a delegation is signed under `host.request` by the
enrolled host key the Execution block names and carries no refresh token;
a refused request is not retried with a token.

Each line is one command.

```verify:cli
cargo test -p statecraft-cli --locked --test host_login
cargo test -p statecraft-hosted --locked --test host_credential
```
