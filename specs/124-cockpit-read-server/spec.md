---
id: "124-cockpit-read-server"
title: "The dev verb serves one repository's typed reads on one loopback origin: session, query routes, chain subscriptions and an embedded verified bundle, with no write route"
status: approved
implementation: pending
created: "2026-12-05"
summary: >
  Amends spec 006 with the dev verb. This is the read-only server and
  protocol slice spec 039 section 3.3 requires before any cockpit screen is
  built, and the one draft 122 names as missing. It binds 127.0.0.1 only,
  checks Host exactly against DNS rebinding, refuses cross-site requests by
  Origin and Fetch Metadata, sends no CORS headers, and opens the browser
  with a single-use launch token in the URL fragment that is exchanged once
  for an HttpOnly SameSite=Strict session. Its query routes are a closed,
  mechanical mapping of the typed read operations, each answering the
  unchanged 007 envelope byte for byte. Its subscription streams change
  notices over the repository's record chain with a cursor of position and
  record hash, resumable, and demands resynchronization on a fork, a
  truncation or an overflow instead of skipping. The UI bundle is embedded,
  independently versioned and verified by digest at startup. Nothing here
  writes; governed commands are a later spec.
amends:
  # Section 3.1: the `dev` verb joins the command surface.
  - "006-command-surface"
depends_on:
  - "001-boundaries-and-authority"
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "007-family-envelope"
  - "027-observation-and-proposals"
  - "029-one-resolved-judge"
  - "039-local-cockpit-authority"
  - "040-application-operations"
  - "048-run-operations"
  - "053-operator-input-record"
  - "063-land-verbs"
  - "082-judges-and-decision"
  - "083-loop-driver"
obligations:
  - id: "R-1"
    kind: requirement
    text: "dev <path> serves one registered repository from one listener on 127.0.0.1, on an operating-system-chosen port unless --port names one, in the foreground of the invoking terminal; it opens no other socket, makes no network request of its own, detaches nothing, and ends with its process; the one route whose operation reads the network is `land.status` (section 3.6), which reaches GitHub only through that operation's `gh` and under --offline is refused `unavailable` without being called."
    anchor: "3-2-binding-and-lifetime"
  - id: "R-2"
    kind: requirement
    text: "Every request whose Host is not exactly 127.0.0.1:<port> is refused; a request carrying an Origin other than http://127.0.0.1:<port>, or a Sec-Fetch-Site other than same-origin or none, is refused; a POST without that exact Origin is refused; no response carries an Access-Control header and OPTIONS is refused."
    anchor: "3-3-host-origin-and-fetch-metadata"
  - id: "R-3"
    kind: requirement
    text: "Each start mints one launch token, delivered only in the URL fragment, valid for 120 seconds and consumed by the first exchange whether it succeeds or not; the exchange returns an HttpOnly SameSite=Strict session cookie and a request token, both held only in the server's memory; every API request other than the exchange needs the cookie and the request token header of one live session."
    anchor: "3-4-the-launch-token-and-the-session"
  - id: "R-4"
    kind: requirement
    text: "Each query route is GET /api/v1/query/<verb> for a verb in section 3.6's closed table, calls that verb's typed library operation with the server's repository root as <path> and the route's named parameters as its other operands, and returns the operation's 007 envelope with bytes identical to the verb's --json output under the same state and clock (the `registry.list` census row of section 3.6, which has no CLI verb, compares its `report` with spec-spine's `registry list --json` instead); no route accepts a path or a repository."
    anchor: "3-6-query-routes"
  - id: "R-5"
    kind: requirement
    text: "A subscription streams change notices for records appended to the repository's chain after a cursor of position and record hash, each notice carrying its own cursor; a cursor whose record hash does not match, whose position is past the chain, a chain that shrinks or changes under a subscriber, and a subscriber that falls more than the buffer behind each end the stream with a resync event naming the reason, never a silent gap; a chain that does not open is reported with its error kind, never as empty."
    anchor: "3-8-subscriptions"
  - id: "R-6"
    kind: requirement
    text: "The UI is one bundle embedded in the binary, carrying its own version and its protocol requirement; at startup the server recomputes the SHA-256 and length recorded at build and refuses to start on a mismatch, a malformed entry or an incompatible protocol; it serves bundle files only from memory and serves no file from any other source."
    anchor: "3-9-the-ui-bundle"
  - id: "R-7"
    kind: requirement
    text: "No route writes: the only non-GET route is the session exchange, every other method is refused, the server calls no writing operation, and it writes no file to the product home, the repository or any log; the one change it may make is the empty `records` directory that opening the chain creates on a home that lacks it (section 3.11's residual)."
    anchor: "3-11-no-write-route"
  - id: "R-8"
    kind: requirement
    text: "Requests, responses, connections, concurrent queries, subscriptions and per-session rates are bounded by section 3.12's limits, and each limit refuses with its named transport reason."
    anchor: "3-12-resource-bounds"
  - id: "I-1"
    kind: invariant
    text: "The server is no hosted control plane, serves no second repository, runs as no background daemon, keeps no persisted read model, and is no second execution owner; every fact it shows comes from a typed operation or the repository's record chain at the moment it is asked."
    anchor: "3-1-what-dev-is-and-what-039-forbids-it-to-become"
  - id: "V-1"
    kind: verification
    text: "Section 3.14's scenarios, each a named test against a dev process on a fixture home: foreign Host, foreign Origin, cross-site fetch metadata, missing session, reused and expired tokens and a leaked cookie without the request token are refused; a same-origin GET without Origin is served; every query route's body equals the verb's --json bytes; a subscription resumes without loss or repeat and resyncs on a mismatched, ahead or rewritten cursor and on overflow; a tampered bundle refuses startup; under --offline `land.status` is refused `unavailable` while every other route answers; no request changes a byte of a populated home or the repository, and on a home without a `records` directory the only change is that empty directory."
    anchor: "3-14-acceptance"
    inputs:
      - "crates/statecraft-cli/src/commands.rs"
      - "crates/statecraft-cli/src/application.rs"
      - "crates/statecraft-cli/src/render.rs"
      - "crates/statecraft-run/src/record.rs"
---

# 124: The cockpit's read-only server and protocol

## 1. Purpose

Spec 039 reopened founding deferral `F-04` for one interface, `statecraft
dev`, and section 3.3 there orders the work: application operations (spec
040, complete), then **the read-only server and protocol**, then dashboard
distribution, then governed commands, each a separately ratified spec. Draft
122 (shared shell and desk) specifies the first screens and names this spec
as missing: "the read-only server and protocol spec that 039 section 3.3
requires, which nobody has drafted yet". Every screen of draft 122 is a read
this server carries; without it the canvas's shell and Desk rows have no
transport, and a cockpit built ahead of it would invent one.

This spec covers no canvas row by itself. It is the transport under the
canvas's shared shell (its top bar's session and freshness elements) and
under every local screen draft 122 and its successors specify. It takes the
design record `statecraft:8fa73bc:docs/design/07-statecraft-dev-local-cockpit.md`
(sections 5, 6, 7, 10 and 12, its "spec B") as direction and restates here,
as spec 039 section 3.3 requires, every requirement and scenario it adopts.

## 2. Territory

No file is claimed. The implementing change establishes the server crate
(`crates/statecraft-dev/`, section 5, 2026-12-09) and declares an additive
`extends` edge on spec 006's `crates/statecraft-cli/` for the `dev` verb and
for the read operations section 3.7 moves out of the binary. A draft that
claimed the missing crate would make the gate refuse (`index check
--fail-on-unresolved`); spec 102 section 2 is the precedent (decision
2026-12-05 below).

## 3. Behavior

### 3.1 What `dev` is, and what 039 forbids it to become

`dev <path> [--port <n>] [--no-open] [--offline]` is a verb of `statecraft-cli` (spec 006
section 3.5's binary; spec 039 writes it `statecraft dev`). `<path>` must be a
registered repository, resolved as every verb resolves it; an unregistered
path is refused before any socket is opened, with the `not-found` envelope
of spec 007 section 3.2. Arming is not required: inspection is not
execution (design record section 8).

Spec 039 section 3.1 grants no exception for a hosted control plane, a
platform panel, multiple repositories, interactive terminals, a preview
channel, a persisted read model, a background daemon, detached runs or cloud
synchronization. This spec stays inside that:

- **One repository.** The root is fixed at startup. No route takes a path, a
  repository or a registration; `project list`, which names other
  registrations, is not routed.
- **No daemon.** `dev` runs in the foreground of the terminal that started
  it and ends with it (on SIGINT, SIGTERM or SIGHUP). It writes no pid file,
  installs no login item and is not draft 121's host worker, which listens
  on no port and is a separate process under that draft's own amendment of
  039.
- **No persisted read model.** Everything the server holds (sessions,
  subscription buffers, the bundle index) is in memory and gone at exit.
- **No execution.** The server calls no operation that launches, accepts,
  decides, lands, halts or answers (section 3.11). A run started at the
  terminal is observed through the chain only; closing a tab or a
  subscription changes no durable state.
- **Nothing hosted.** The page makes no request off the loopback origin,
  and the server makes none of its own. The one route whose operation
  reads the network is `land.status`, through the operator's `gh` as spec
  063 section 3.6 reads it (section 3.2 rule 3). Whether the cockpit may ever read the hub is draft 122's
  open item 1 and is not decided here.

### 3.2 Binding and lifetime

1. The server binds one TCP listener on `127.0.0.1`, never `0.0.0.0`, `::`,
   `::1` or a host name. Without `--port` it binds port 0 and uses the port
   the operating system assigns. With `--port <n>`, `n` must be 1024 to
   65535; a port in use is refused exit 2, `port-in-use`, with nothing
   served.
2. After binding and before accepting, it prints to standard error one line
   naming the origin `http://127.0.0.1:<port>`, the session name of section
   3.4, and the bundle version. Unless `--no-open` is given it opens the
   system browser at `http://127.0.0.1:<port>/#launch=<token>`; with
   `--no-open` it prints that URL on the same stream instead. The token
   appears nowhere else.
3. It opens no other socket and resolves no name of its own. The embedded
   bundle needs no network. The one network-dependent route is
   `land.status` (section 3.6), whose operation reads GitHub through the
   operator's `gh`; no other route's answer depends on the network (spec
   039 section 3.2). The design record's `--offline` flag is kept for that
   route alone: with it, `land.status` is refused `unavailable` (503)
   without its operation being called; without it, an unreachable network
   is that operation's own failure envelope (spec 063, exit 4), returned
   byte for byte like any other answer. Either way every other route keeps
   working.
4. On SIGINT, SIGTERM or SIGHUP it stops accepting, ends every subscription
   with a `closing` event, and exits 0. With `--json` it then writes one
   envelope, verb `dev`, whose report counts requests served and refused by
   reason. A refusal before binding is an envelope exit 2 or 3 as usual.

### 3.3 Host, Origin and fetch metadata

The defence against DNS rebinding is the exact `Host` check; the defence
against cross-site requests is `Origin` and Fetch Metadata. In order, for
every request:

1. `Host` must equal `127.0.0.1:<port>` byte for byte. `localhost`, another
   port, a trailing dot or an absent `Host` is refused `host-mismatch`. A
   rebinding page that resolves its own name to 127.0.0.1 sends its own name
   here.
2. When `Origin` is present it must equal `http://127.0.0.1:<port>`;
   otherwise `origin-mismatch`. `null` is a mismatch.
3. When `Sec-Fetch-Site` is present it must be `same-origin` or `none`;
   `same-site` and `cross-site` are refused `cross-site`. A page on another
   loopback port is `same-site` and is refused.
4. A `POST` (only the exchange exists) must carry rule 2's `Origin`; a
   missing one is refused `origin-required`, because browsers always send it
   on such requests.
5. `GET` and `HEAD` on `/api/*` need not carry `Origin`, because browsers
   omit it on same-origin `fetch` reads; they are authorized by rule 1 and
   the session of section 3.4.
6. Document and bundle-file `GET`s need rule 1 only; they carry no
   repository data.

No response carries any `Access-Control-*` header, `OPTIONS` is refused
`method-not-allowed`, and so no preflight can succeed: a cross-origin page
can neither read an answer nor send the request token header.

### 3.4 The launch token and the session

**Why a token on loopback.** Loopback is not private to the person who ran
`dev`. Other accounts on the machine can connect to `127.0.0.1:<port>`, and
any page in the person's browser can aim requests at it. The Host and Origin
checks stop the browser-borne cases; they do not stop another local account
or a non-browser client, which can send any headers. The token is the one
thing that only the terminal that launched `dev` received. Processes of the
**same** account are not defended against: they can read the product home
and the record chain directly, and the token passes through the browser's
command line when `dev` opens it. That residual is stated, not hidden
(constitution VIII).

1. **Launch token.** 256 random bits, base64url. One per start. It is
   valid for 120 seconds and is consumed by the first exchange that presents
   it, whether that exchange succeeds or not. A second session needs a new
   start of `dev` (decision below).
2. **Exchange.** `POST /api/v1/session` with body `{"launch":"<token>"}`
   (at most 1 KiB), under section 3.3 rules 1 to 4. It is the one request
   that needs no session. On success it answers with:
   - a cookie `statecraft-dev-<port>=<256 random bits>`, `HttpOnly`,
     `SameSite=Strict`, `Path=/`, no `Domain`, no `Expires` or `Max-Age`.
     The port is in the name because browsers do not separate cookies by
     port, so two `dev` processes must not overwrite each other's;
   - a JSON body with a **request token** (another 256 random bits) and the
     session's public **name**, `cockpit-<12 hex>`, which is not a secret and
     is what spec 053 section 3.4's control grant would name in a later
     commands spec.
3. **Every other `/api/*` request** must carry the cookie and the header
   `X-Statecraft-Request: <request token>` of the same live session;
   otherwise `no-session`. The page keeps the request token in its origin's
   `localStorage`, which another port's page cannot read. A cookie leaked
   to another service on 127.0.0.1 (which the browser does send, ports
   notwithstanding) is useless without it, and a custom header from another
   origin would need a preflight section 3.3 refuses.
4. **CSRF.** Spec 039 section 3.3 requires CSRF protection for writes. The
   request token is that protection, compared in constant time, and is
   required on every API request, reads included; this spec has no write
   for it to guard beyond the exchange (section 3.11).
5. Sessions live in the server's memory and end when it exits. The page
   reads the fragment once and removes it with `history.replaceState`; the
   server never sees it in a request line or a log.

### 3.5 Discovery and versions

`GET /api/v1/runtime` answers the server's own facts, not a domain answer:
the CLI version, the protocol version (`1.0`), the bundle version and
digest, the repository's root and its record key (spec 003's
`repository::key`), the session name, and the capability list: one entry
per routed query verb, plus `subscribe` exactly when section 3.8's
operation exists. The `land.status` entry is marked `network`, and under
`--offline` it is marked `unavailable`. Capabilities describe; they grant nothing (spec 039
section 3.2). Three version numbers stay apart: CLI, protocol (MAJOR on a
breaking change, MINOR on an additive one) and bundle.

### 3.6 Query routes

A query route is `GET /api/v1/query/<verb>`, where `<verb>` is the 007
dotted name. The table is closed; a verb not in it is `unknown-route`.

| Route | Operation | Named parameters |
|---|---|---|
| `work.list` | `work list <path>` | none |
| `work.show` | `work show <path> <spec-id>` | `spec-id` |
| `run.list` | `run list <path>` | none |
| `run.show` | `run show <path> <run-id>` | `run-id` |
| `run.events` | `run events <path> <run-id> [--after <cursor>]` | `run-id`, `after` |
| `review.show` | `review show <path> <run-id>` | `run-id` |
| `loop.show` | `loop show <path>` | none |
| `proposal.list` | `proposal list <path>` | none |
| `proposal.show` | `proposal show <path> <id>` | `id` |
| `land.status` | `land status <path>` (draft 125 section 3.7) | none |
| `registry.list` | the census read below: `registry list --json` at `<path>` through spec 029's resolved judge | none |

The mapping is mechanical:

1. `<path>` is always the server's root; no parameter supplies it.
2. Each named parameter becomes the operand of the same name, at most 256
   bytes. A parameter the row does not name is refused
   `unknown-parameter` and never reaches the operation. A missing one
   reaches it as absent, and the operation answers its own usage envelope.
3. The operation is the typed library call the verb's adapter makes, with
   the process clock as the verb's (spec 040 section 5, 2026-10-12).
4. The response is `200`, `Content-Type: application/json`,
   `Cache-Control: no-store`, header `X-Statecraft-Exit: <exitCode>`, and a
   body that is the operation's spec 007 envelope, byte for byte what the
   verb writes on standard output under `--json`. A refusal, a usage error
   and a failure are envelopes too; an HTTP `200` is never evidence of
   success (design record section 5).
5. `run.events`'s `after` is spec 048 section 3.6's cursor, passed
   unchanged. It carries a position and no hash; continuity across a fork
   is the subscription's job (section 3.8), not this route's.
6. `land.status` is the one network-dependent route (section 3.2 rule 3).
   It needs draft 125 section 3.7's `<path>` operand, so it is
   `capability-absent` until that operation exists; then it receives the
   root like every other route. Under `--offline` it is refused
   `unavailable` and its operation is not called.

**The census row.** A lifecycle census (M-1) has no CLI verb: draft 125
section 3.1 drops it because spec-spine's `registry list --json` answers
it. By the owner's decision of 2026-12-06 (section 5; draft 125's open
item 1, option (a)) the table carries `registry.list`, no named
parameters: a typed read in `statecraft_cli::application` that reads
`registry list --json` through spec 029's one resolved judge, as `work
list` reads it, answering a 007 envelope whose `report` is that output
unchanged. `work list --json` does not carry the rows.

A transport refusal (section 3.13) is never an envelope: its body is
`{"transport":{"status":<n>,"reason":"<word>"}}`, with no `schemaVersion`,
`verb` or `outcome`, so a client cannot mistake it for a domain answer.

### 3.7 The read operations: existing and missing

Verified against `main` at `555382e`:

| Read | Callable today | Where |
|---|---|---|
| `review show` | yes | `decision::show(ctx, path, run_id)` (spec 082) |
| `loop show` | yes | `loops::show(ctx, path)` (spec 083) |
| `run events` | yes | `application::run_events(ctx, path, run_id, after)` (spec 048) |
| `proposal list`, `proposal show` | yes, argument-shaped | `observe::proposal_list`, `observe::proposal_show` (spec 027) |
| `work list`, `work show` | no | assembled in `main.rs` (`work_verb`): report source, policy, override journal and selection |
| `run list`, `run show` | no | assembled in `main.rs`: chain open, halt fold, tamper view, work order |
| `land status` | no | `land::act` prints and returns an exit code; reads GitHub; draft 125 section 3.7 adds the `<path>` operand and the operation |

The implementing change moves `work list`, `work show`, `run list` and `run
show` into `statecraft_cli::application` as spec 040 moved the writing
operations, admission inside, the binary keeping argv and rendering, with
differential tests comparing envelope bytes (spec 040 section 3.2's method,
criterion `A-EQ-READ` here). That is placement under spec 006's crate, not
new semantics.

Missing, not built here, each `not available` in the capability list until
its owner specifies it:

| Id | Missing read | Owner |
|---|---|---|
| M-1 | lifecycle census of every spec | this spec's typed read, routed as `registry.list` (section 3.6; section 5, 2026-12-06); draft 125 section 3.1 drops it as a verb |
| M-2 | every run's `review show` summary in one answer | draft 125 (draft 122 M-2) |
| M-3 | record times on run answers | draft 125 (draft 122 M-3) |
| M-4 | repository-wide change notices after a cursor of position and record hash | draft 125 section 3.5, `record events` (draft 122 M-4); section 3.8 needs it |
| M-5 | whether a live attempt's supervisor is running | draft 125 (draft 122 M-5) |
| N-1 | specification-state notices: spec-spine's closure and index digests, so a view of specs knows it is stale (spec 039 section 3.2 keeps them apart from the chain cursor) | named here; recommended draft 125 or an amendment to 003 |
| N-2 | `land status` as a typed operation taking the root as context | draft 125 section 3.7 (`land status <path>`), which amends 063; routed as `land.status` |

### 3.8 Subscriptions

`GET /api/v1/events` answers `text/event-stream`. The page reads it with
`fetch` and a streaming body, not `EventSource`, because `EventSource`
cannot send section 3.4's request token header (decision below).

1. **Cursor.** `<position>:<record-hash>`, draft 125 section 3.5's
   syntax: the zero-based position of a complete record in the
   repository's chain and that record's `record_hash`, the hash
   attest-ledger links it by. It is chain state only, never a Git revision or a spec-spine
   digest (spec 039 section 3.2).
2. **Source.** The stream is the mechanical mapping of M-4's typed
   operation (`record events`, draft 125 section 3.5), called with the server's root and the cursor. The server opens
   no chain itself. Until M-4 exists the route answers `capability-absent`,
   `subscribe` is absent from the capability list, and the page refreshes
   only when the operator asks; there is no polling of queries (design
   record section 13: live views come from the subscription path, never a
   dashboard poller).
3. **Start.** With no `after` (and no `Last-Event-ID`), the first event is
   `head`, carrying the current head cursor, or `empty` for a chain with no
   records. A page subscribes, then queries; any later notice means its
   answers may be stale, and it asks again.
4. **Notice.** Each appended record yields one event `record` with `id:`
   its cursor and data `{"position", "recordHash", "entry": {"kind",
   "subject", "run_id"}}`, each member copied unchanged from the `record
   events` event of the same name; a record `record events` returns with
   `entry: null` and `undecodable: true` yields a notice with those two
   members. A notice says something changed; it is not the record and
   not the authority on it (design record section 6). Facts are re-read
   through section 3.6's routes.
5. **Observation.** The server learns of appends by re-asking M-4 at most
   once a second and when the chain file's length changes; a missed or
   coalesced hint costs latency, never a notice, because each call resumes
   from the last cursor sent.
6. **Resume.** A request with `after=<cursor>` (or `Last-Event-ID`) whose
   record exists at that position with that hash continues with the next
   position: no notice missed, none repeated.
7. **Resynchronization.** The stream ends with event `resync` and one
   reason, and never skips:
   - `cursor-mismatch`: the record at the position has another hash (a
     fork, or a cursor from another repository's chain);
   - `cursor-ahead`: the position is past the chain's last complete record
     (a truncated or replaced chain);
   - `chain-rewritten`: while streaming, the chain shrank or a sent
     position's hash changed. Spec 003's chain is append-only, so this is a
     defect, shown as one, never repaired;
   - `buffer-overflow`: the subscriber fell more than 1024 notices behind.
   The page discards its cursor, re-reads its views and subscribes afresh.
8. **Unreadable chain.** When M-4 answers a refusal or failure (a chain
   that does not verify, is filed elsewhere or does not read), the stream
   sends `unavailable` with the envelope's `error.kind` and ends. It is
   never shown as an empty chain. A torn tail (spec 003 section 3.8) is
   reported once as `torn-tail`, and notices continue to the last complete
   record.
9. A comment line every 15 seconds keeps the connection open. Closing it
   changes nothing durable.

### 3.9 The UI bundle

1. **One bundle, embedded.** The binary carries one bundle: a tar of static
   files with a manifest naming the bundle's own version (semver, separate
   from the CLI's), the protocol MAJOR and least MINOR it needs, and the
   capabilities it requires. The build records the tar's SHA-256 and length
   in the binary.
2. **Verified at startup.** Before binding, the server recomputes the
   digest and length over the embedded bytes and reads every entry; it
   refuses to start, exit 2, on a mismatch (`bundle-digest-mismatch`), on an
   entry with `..`, an absolute name, a link, a special file, a duplicate
   name, an entry over 8 MiB or a total over 32 MiB (`bundle-malformed`),
   and on a protocol MAJOR it does not speak or a newer least MINOR
   (`bundle-incompatible`). Every other verb is unaffected.
3. **Served from memory.** Files are served only from the index built in
   rule 2, by exact name, `/` meaning `index.html`. No request maps to a
   filesystem path.
4. **Pinned.** The bundle a binary serves is the bundle it was built with,
   for its whole lifetime. Its trust is the CLI release's trust and nothing
   more; it adds no root. Installing, updating, pinning another or rolling
   back a bundle (`dev ui ...`), signed manifests under spec 035's root, and
   the asset host belong to the dashboard distribution spec spec 039
   section 3.3 orders next, whose production keys wait on the owner's 035
   ceremony.
5. **First content.** Until draft 122's screens are built, the bundle shows
   the runtime answer and lets the operator run any routed query and read
   its envelope, so the protocol is exercised end to end.

### 3.10 Response headers

Every response carries `Content-Security-Policy: default-src 'none';
script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self';
connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors
'none'`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`,
`Cross-Origin-Opener-Policy: same-origin` and
`Cross-Origin-Resource-Policy: same-origin`. No remote script, font, image
or telemetry origin exists. API responses carry `Cache-Control: no-store`.

### 3.11 No write route

The only route that is not `GET` or `HEAD` is the exchange of section 3.4.
Every other method on every path is refused `method-not-allowed`. Section
3.6's table holds only reads; no writing verb (`run`, `accept`, `review
decide`, `review land`, `review hold`, `land open`, `land record`, `run
answer`, `input note`, `halt`, `resume`, `proposal admit` and the rest) is
reachable, and a test holds the closed list of writing verbs and fails
when any appears in the table. The server writes no file to the product home, the repository or a
log file; its only output is the terminal of section 3.2. The one
exception is the directory named in the residual below.

Residual: `Chain::open` creates the home's `records` directory when it is
absent. On a home that has run anything it exists, and section 3.14's
no-write test checks that home byte for byte; a home that never recorded anything gains
an empty directory, and that is stated, not hidden. This is the only change
`R-7` admits: no file is created or modified, and section 3.14 checks both
cases.

Governed commands (spec 039 section 3.3's last slice) add write routes, the
control grant of spec 053 section 3.4 against the session name, and
idempotency and preconditions, in their own spec.

### 3.12 Resource bounds

| Bound | Limit | Refusal |
|---|---|---|
| Request line and headers | 16 KiB | `request-too-large` (431) |
| Request body | none, except the exchange's 1 KiB | `request-too-large` (413) |
| Parameter value | 256 bytes | `request-too-large` (414) |
| Open connections | 32 | connection closed at accept |
| Concurrent queries | 4; a fifth waits up to 5 s | `busy` (503) |
| Response body | 16 MiB | `response-too-large` (500) |
| Subscriptions | 8 per server | `busy` (503) |
| Rate per session | 20 requests a second, burst 40 | `rate-limited` (429) |
| Idle non-stream connection | 30 s | connection closed |
| Exchange attempts | one per start | `no-session` (401) |

Operations are synchronous and cannot be cancelled, so concurrency, not a
timeout, bounds them; no async runtime enters the core crates (spec 040
section 3.1).

### 3.13 Refusals

Transport refusals, each with section 3.6's transport body: `host-mismatch`
(403), `origin-mismatch` (403), `origin-required` (403), `cross-site` (403),
`no-session` (401), `unknown-route` (404), `unknown-parameter` (400),
`method-not-allowed` (405), `capability-absent` (404), `unavailable` (503,
`land.status` under `--offline` only) and section 3.12's.
Startup refusals, as `dev`'s envelope, exit 2: `port-in-use`,
`bundle-digest-mismatch`, `bundle-malformed`, `bundle-incompatible`; an
unregistered path is `not-found`. A domain refusal is always the
operation's own envelope with status 200.

### 3.14 Acceptance

Each a named test against a `dev` process on a fixture home and repository
(no provider, no network), adopted from design record section 12 where
marked:

1. Foreign `Host`, `localhost` Host, foreign or `null` `Origin`: refused (12).
2. `POST` exchange without `Origin`: refused (12).
3. API `GET` with `Sec-Fetch-Site` `cross-site` or `same-site`: refused (12).
4. Same-origin API `GET` and subscription without `Origin`, valid Host and
   session: served (12).
5. No session, other than the exchange: refused (12). Cookie without the
   request token, and request token without the cookie: refused.
6. Valid unused token, valid Host and Origin: session established (12).
   Reused token, token after 120 seconds, wrong token then right token:
   refused.
7. Every route of section 3.6: body equal to the verb's `--json` bytes for
   the same fixture and fixed clock, including a refused and a usage case
   (12: same operation through verb and HTTP); `A-EQ-READ` for the four
   moved operations.
8. Unknown route, unknown parameter, a `path` parameter, `OPTIONS`, `PUT`,
   `DELETE` and `POST` elsewhere: refused; no response carries an
   `Access-Control-*` header.
9. Subscription (with M-4, or a fake of its answer until draft 125 lands):
   resume after a dropped connection with nothing missed or repeated;
   resync `cursor-mismatch`, `cursor-ahead`, `chain-rewritten` and
   `buffer-overflow`; `unavailable` on a chain that does not verify (12:
   past the buffer, resynchronization, no silent gap).
10. Embedded bundle with one byte changed, a traversal entry, a link entry
    and an oversize entry: `dev` refuses to start and `run list` still
    answers (12).
11. With a populated home, every route called: the home and repository
    trees are byte-identical before and after; the process opened one
    socket. With a home that has no `records` directory, every route
    called: the only difference after is that empty directory, and no file
    in either tree is created or changed.
12. Closing a subscription while the fixture appends: nothing durable
    changes (12: tab closed).
13. Absent evidence and an unknown outcome reach the page as the envelope
    says them (12): the bundle's envelope view renders `report` and
    `error` unchanged.
14. Under `--offline`, `land.status` is refused `unavailable` and its stub
    `gh` is never invoked, while every other route answers; without it, a
    stub `gh` that fails for the network yields the verb's own exit 4
    envelope, byte for byte.

## 4. Out of scope

- Every write route, governed command, control grant and idempotency key
  (spec 039 section 3.3's commands slice).
- Bundle distribution, signing, the asset host, `dev ui` verbs and the 035
  ceremony (the distribution slice).
- The screens: draft 122 and its successors.
- M-2 to M-5 (draft 125 desk aggregate reads), N-1, N-2's operation
  (draft 125 section 3.7), and M-1 except as section 3.6's conditional row.
- The hub, the phone, team and cross-repository views; the platform panel
  of design record section 9.
- Parallel lanes (draft 120): the server observes whatever the chain
  records and claims nothing about how many attempts may be live (`F-10`
  stands). Human-act signatures (platform 004 A-03), platform review words
  (platform 005 against spec 082) and memory (`I-08`, `F-08`): nothing here
  records an act, maps a word or reads memory.

## 5. Resolved decisions

**2026-12-05: no claimed territory, `implementation: pending`.** The crate
does not exist and a draft claiming it would make the gate refuse; spec 102
section 2 is the precedent. Unlike draft 122, nothing here waits on another
spec to be built: every route but the subscription has its operation today
or moves it under section 3.7, so the draft is `pending`, not `deferred`.

**2026-12-05: a request token on every API request, not the cookie alone.**
The design record authorizes reads by Host and cookie. Browsers send a
127.0.0.1 cookie to every port, so any other loopback service the browser
visits would receive it. A header held in origin-scoped storage closes
that; it is stricter than the design record and weakens nothing in 039.

**2026-12-05: one launch token per start.** A second token needs a channel
into the running process, which would be a second door; restarting `dev` is
cheap and changes nothing durable.

**2026-12-05: no `Secure` attribute and no `__Host-` prefix.** The origin
is plain HTTP on loopback; `__Host-` requires `Secure`, which not every
browser honours on `http://127.0.0.1`.

**2026-12-05: `fetch` streaming, not `EventSource`.** `EventSource` cannot
send the request token header. The wire format stays `text/event-stream`.

**2026-12-05: notices, not records, on the stream.** Spec 039 section 3.2
and the design record make the chain and the typed operations the
authority; a stream that carried records would be a second read of the
chain beside them.

**2026-12-05: transport refusals are not envelopes.** Spec 007's envelope is
a verb's answer; a refused Host never reached a verb. A distinct body keeps
an operation's refusal and the server's apart.

**2026-12-05: no polling.** Draft 122's top bar offers `polling` as a
freshness word. This spec gives no poller (design record section 13); until
`subscribe` exists the word is `manual`, and draft 122 should read it so.

**2026-12-05: `land.status` is routed as the one network-dependent read.**
Draft 122's Desk shows owner approvals from `land status` and already
shows it unavailable offline; leaving it unrouted would make the screen
invent a transport. The server still opens no socket of its own; the read
goes through spec 063's `gh` as at the terminal, and `--offline` refuses
it `unavailable` so an operator can keep the cockpit fully local. Writer's
choice in the reconciliation of the screen drafts: a transport refusal under
`--offline`, and the operation's own failure envelope otherwise, so that
section 3.6 rule 4's byte equality is never broken.

**2026-12-05: the cursor and notice members are draft 125's.** Draft 125
section 3.5 defines `record events`; the notice copies its members
(`recordHash`, `entry.run_id`) and its cursor syntax rather than renaming
them, so "mechanical" means literally that.

**2026-12-06 (owner's decision): the server reads the census.** Former
open item 5, option (a), as draft 125's open item 1 was decided. The server
reads `registry list --json` through spec 029's one resolved judge behind a
typed operation and routes it as `registry.list` (section 3.6); `work list
--json` is not widened (option (b)). Draft 122 R-1's rule that the cockpit
reads spec-spine only through this server is met by that route.

**2026-12-09 (owner's decision): one synchronous HTTP crate, pinned exactly.**
Former open item 1, option (b), as recommended. The implementing change
chooses the crate (such as `tiny_http`) after a maintenance and advisory
review. No async runtime enters the workspace, parsing is not hand-written,
and there is one dependency to audit.

**2026-12-09 (owner's decision): the server lives in its own crate.** Former
open item 2, option (a), as recommended and as the design record places it:
`crates/statecraft-dev/`, owned by this spec and linked only by the `dev`
verb. Core crates and the CLI crate gain no HTTP dependency, and `D-02`'s one
owner per crate holds.

**2026-12-09 (owner's decision): the bundle's sources and build live in this
repository.** Former open item 3, option (a), as recommended, together with
cli draft 122's open item 2: a pinned JavaScript toolchain builds the bundle
in its own CI job, and the built tar is committed beside a reproducibility
check. The bytes the binary embeds are reviewable and reproducible here, and
`cargo build` needs no JavaScript toolchain. The CI job is a change to the
check suite and is proposed on its own.

**2026-12-09 (owner's decision): queries ship before M-4.** Former open item
4, option (a), as recommended: `subscribe` arrives with cli draft 125's M-4.
The protocol and its security are proven on reads before any live view, and no
poller is built in the meantime.

### Open for the owner

| Item | Options | Recommended | Consequence |
|---|---|---|---|
| 1. HTTP implementation | Closed by the owner on 2026-12-09 (section 5): option (b), one synchronous crate pinned exactly, chosen by the implementing change after a maintenance and advisory review | (b) | Kept as a numbered row so later references stay stable. |
| 2. Where the server lives | Closed by the owner on 2026-12-09 (section 5): option (a), a new crate `crates/statecraft-dev/` owned by this spec | (a) | Kept as a numbered row so later references stay stable. |
| 3. Where the bundle's sources and build live | Closed by the owner on 2026-12-09 (section 5): option (a), in this repository, built by a pinned JavaScript toolchain in its own CI job | (a) | Kept as a numbered row so later references stay stable. |
| 4. Ship before M-4 | Closed by the owner on 2026-12-09 (section 5): option (a), queries ship first and `subscribe` arrives with cli draft 125's M-4 | (a) | Kept as a numbered row so later references stay stable. |
| 5. The lifecycle census (draft 125's open item 1) | Closed by the owner on 2026-12-06 (section 5): option (a), `registry.list` (section 3.6) | (a) | Kept as a numbered row so later references stay stable. |
