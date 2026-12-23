---
id: "013-supervised-wire-witness"
title: "Supervised adoption of one wire-witness sidecar per attempt"
status: approved
# Ratified 2026-10-01 in 4c727ec. Implementation landed as a PR stack, and
# its last change moved `implementation` to complete.
implementation: complete
created: "2026-09-26"
summary: >
  Amends 003 and 004 so Statecraft may adopt wire-witness as an exact linked
  producer, bracket one sidecar as its own durable effect, supply one
  per-attempt loopback proxy endpoint to the child, and report confinement and
  witness posture without treating testimony as authority or creating a
  general sidecar host.
amends:
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
extends:
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  # Section 3.6.1: the endpoint exception is measured under the real policy by
  # the fixed probe, which only the binary carries. Additive: tests only.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # Sections 3.1, 3.3 and 3.6: the producer's home path, the reserved child
  # endpoint and the sidecar's admission live with the child's admission.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "001-boundaries-and-authority"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
interface_references:
  - corpus: "wire-witness"
    spec: "005-binding-and-sidecar-protocol"
    digest: "sha256:a8195055f0efc508abf86c7fbf86f577cce5556d12d8f3dfe67fd486a988f65d"
    sections:
      - anchor: "3-1-attemptbinding"
        digest: "sha256:68aafeb66bf494eda066bff13eb506fce5f9a8b3777505a74d98ec09fa8e11ca"
      - anchor: "3-2-versioned-stdio"
        digest: "sha256:d64434f79125e34a81f99f23670275a9d7946a02df05d34b8deee56e10fca8ec"
      - anchor: "3-3-bracketed-lifetime"
        digest: "sha256:b40040b08f584f275ea4f52b4281378c23fd365c783e888fb957acf81cd9c5f1"
    obtained: "2026-09-26"
    rationale: >
      Adopt the exact attempt-binding, stdio, and bracketed-lifetime contract
      rather than infer a sidecar protocol locally. The producer's
      code-formatted `AttemptBinding` heading canonicalizes exactly to
      `3-1-attemptbinding`.
obligations:
  - id: "I-1"
    kind: invariant
    text: "Statecraft mints the run id, attempt, and effect id before spawn, and every sidecar record repeats all three unchanged."
    anchor: "3-2-attempt-binding-and-effect-bracketing"
  - id: "I-2"
    kind: invariant
    text: "Only the witness sidecar parses hostile TLS, HTTP, SSE, or WebSocket traffic; the trusted supervisor treats protocol messages and artifacts as bounded data."
    anchor: "3-4-hostile-traffic-stays-out-of-the-supervisor"
  - id: "R-1"
    kind: requirement
    text: "Each attempt has at most one supervisor-owned witness sidecar and exactly one supplied per-attempt loopback endpoint when witness capture is requested."
    anchor: "3-3-one-sidecar-and-one-endpoint"
  - id: "R-2"
    kind: requirement
    text: "Every attempt records one accurate witness posture, while task or acceptance policy alone decides whether missing evidence refuses acceptance."
    anchor: "3-7-witness-posture-and-policy"
---

# 013: Supervised wire-witness adoption

## 1. Purpose

Specs 003 and 004 already own durable effects, provider supervision, and the
protected evidence boundary. They currently permit no process outside the
confinement to act for the child and explicitly refuse loopback. A witnessed
attempt therefore needs an authority amendment, not an implementation detail.

This spec permits one narrow linked producer and one narrow sidecar role. It
does not make Statecraft a plugin host, does not make wire-witness authoritative,
and does not let observation decide acceptance.

## 2. Territory

This spec owns no product code. A later implementation reaches the run record
through spec 003 and the generic adapter plus the current provider adapter
through spec 004, using only the `extends` edges above.

The linked producer input used to draft this contract is wire-witness commit
`f701a7b51e492ec98bf6b160bfd3e3f8bdf7990d`, tree
`db9513c5faf81427c18468119590b2c2a712b4e6`, spec 005 content digest
`sha256:a8195055f0efc508abf86c7fbf86f577cce5556d12d8f3dfe67fd486a988f65d`.
That producer spec was draft at the cited commit. Its owner later ratified the
exact bytes, but no release or Statecraft adoption follows from that act.

## 3. Behavior

### 3.1 Linked-producer adoption

wire-witness is linked or executed as a versioned product dependency. It is
never discovered from a runtime plugin directory and never loaded through a
general extension API. An adopted producer identity contains:

1. an exact immutable release version and artifact digest;
2. the `wire-witness.sidecar/1` interface identity;
3. the supported `AttemptBinding` and terminal-message schema versions;
4. the exact interface digest verified against the producer corpus;
5. the qualification record for that artifact on every supported platform;
6. the Statecraft release range that adopts it; and
7. the rollback identity that remains supported until the upgrade is accepted.

The draft commit in section 2 is sufficient to pin this proposed contract. It
is not a releasable dependency. Implementation refuses an unavailable,
unreleased, digest-mismatched, interface-stale, or unqualified producer rather
than selecting another executable from `PATH` or negotiating an undocumented
shape. An upgrade changes the adoption ledger, reruns interface verification
and compatibility fixtures, reruns platform qualification, and is reviewed as
a Statecraft dependency change. Rolling back restores the prior exact producer
and its compatible Statecraft identity. It never silently widens a version
range.

### 3.2 Attempt binding and effect bracketing

For every attempt, Statecraft owns `run_id` and `attempt`. If witness capture is
requested, Statecraft also mints a fresh non-empty `effect_id`. It writes and
durably acknowledges one sidecar-effect intent carrying the three values before
starting the sidecar. The sidecar receives:

```text
AttemptBinding { run_id, attempt, effect_id }
```

Every readiness, finding, exchange, and terminal message must repeat those
three values byte for byte. Statecraft binds records by the supplied tuple and
the dedicated stdio channel for this launched effect. It never establishes or
repairs binding from a timestamp, process id, child-provided header, connection
order, filesystem timing, log proximity, provider request id, or content.

The sidecar effect has exactly one closing outcome. The outcome repeats the
`effect_id` and records:

- the capture digest or an explicit reason no digest exists;
- the attestation identity or explicit `unknown`;
- `complete`, `incomplete`, `absent`, or `unknown` capture completion, with
  every supplied gap reason;
- `finished`, `failed`, `stopped`, `killed`, or `unknown` sidecar termination;
- the exact producer and interface identities; and
- the final witness posture from section 3.7.

EOF, malformed protocol, duplicate readiness, a duplicate terminal message,
or supervisor interruption never synthesizes a successful outcome. When no
closing outcome is durable, spec 003's existing fold retains the open effect
for reconciliation. A retry creates a new attempt and new effect identity. It
does not reuse the old CA, endpoint, or effect.

### 3.3 One sidecar and one endpoint

At most one wire-witness sidecar belongs to an attempt. Statecraft starts it,
owns its lifetime, retains the process handle for supervision, and terminates
it after the child and capture closure. A child cannot request, replace, or
start a sidecar through this contract.

When capture is requested, the sidecar reports one ready endpoint over the
dedicated protocol. Statecraft validates that the bound ready message reports
the single reserved per-attempt TCP endpoint, that its reported address is
loopback, and that it remains the endpoint expected by the sidecar
qualification. On Linux this validates the reported address, not OS-enforced
address restriction; section 3.6.1 records that residual explicitly.
Statecraft then supplies exactly that endpoint to the child in the constructed
environment. The child receives no sidecar discovery path, fallback proxy,
proxy list, or general loopback permission. A second endpoint, an endpoint not
carried by the bound ready message, a wildcard listener, or a non-loopback
reported address refuses child spawn.

The endpoint is a transport exception, not an identity. The binding remains
the tuple in section 3.2 even if a port number is reused after an attempt ends.

### 3.4 Hostile traffic stays out of the supervisor

The sidecar, not the trusted Statecraft supervisor, terminates child-facing
TLS and parses HTTP/1.1, HTTP/2, SSE, WebSocket, provider streaming events, and
malformed or unknown wire input. Statecraft reads only the bounded versioned
stdio protocol and bounded artifacts after custody closes. It treats every
sidecar string, path, count, digest, gap, and attestation field as untrusted
testimony until the applicable verifier and admission policy judge it.

Statecraft never imports a proxy parser, forwards hostile frames through its
run record decoder, or interprets a captured provider message as a command.
Protocol limits bound line size, message count, artifact size, and shutdown
time before any sidecar is launched.

### 3.5 Ephemeral CA custody

Every witnessed attempt uses one fresh CA. The sidecar creates the private key
after the effect intent is durable and retains it only in its memory. The key
is never passed through stdio, environment, command arguments, the run record,
the exchange directory, an artifact path, or supervisor memory. Statecraft may
receive only the child-visible CA certificate path from the bound ready
message, validates it as a regular bounded file in the attempt's sidecar area,
and supplies that certificate path to the child.

Sidecar termination destroys the in-memory key. Crash or forced termination is
reported as a termination state, never as proof of zeroization. A persistent
private-key path, a certificate outside the per-attempt area, or a second CA
refuses child spawn. If private-key material appears in a protocol field after
spawn, Statecraft refuses the attempt, stops the child and sidecar, and records
the custody violation. It never continues capture with exposed key material.

### 3.6 Confinement amendment

This section narrowly amends spec 004 section 3.18 rules 3, 6, 7, 8, 11, and
12. Every other protected path, writable-root, preflight, and residual rule
continues unchanged.

#### 3.6.1 The child

The child remains under spec 004's existing confinement. Its only new route to
a process outside that confinement is TCP connect to the exact per-attempt
loopback endpoint from section 3.3. It may not bind a listener, connect to any
other loopback port, connect to the sidecar by a Unix socket, signal it, or
reach a general local agent.

On macOS, the generated Seatbelt profile adds one network-outbound exception
for the exact loopback address and TCP port after all other loopback access is
denied. The launch self-test must connect to the supplied endpoint and must be
refused on another loopback port and a non-loopback address using that port.

On Linux, the existing Landlock ruleset adds TCP connect permission for the
endpoint port and the existing seccomp family restriction remains. Landlock
mediates the port, not the destination address. It therefore cannot prove that
the connection is loopback. Statecraft records `loopback-address-unenforced`
and the exact port as a residual. The launch self-test must connect to the
supplied endpoint and must be refused on another TCP port. This proves the
port restriction only; it does not prove the destination address. The sidecar
binds the reserved port before child spawn; a bind failure or loss of the
bound ready channel refuses spawn. No report may call the Linux address
restriction enforced.

#### 3.6.2 The sidecar

The sidecar is supervisor-owned but is not trusted to reach Statecraft evidence
or authority. It runs under a separate confinement profile whose writable set
is only its per-attempt output and certificate area plus its own bounded
temporary directory. It cannot read or write the run chain, override journal,
state authority, launch records, operator checkout, child workspace, another
attempt, provider configuration, Git state, credentials beyond the inherited
provider connection it proxies, or any publication mechanism.

On macOS, a separate Seatbelt profile permits binding only the selected
loopback endpoint, permits outbound network connections only as required by
the capture allowlist, and applies the protected-set and process-route denials
from spec 004. Its self-test proves the protected path denials, endpoint bind,
refusal of another listener, and refusal of a disallowed outbound target.

On Linux, a separate Landlock ruleset grants only its output paths, TCP bind on
the selected endpoint port, and outbound TCP ports required by the capture
allowlist, with `no_new_privs`, the existing signal and abstract-socket scopes,
and the existing seccomp family, user-namespace, and `io_uring` denials.
Landlock cannot restrict either bind or connect by address, and does not
mediate UDP. Those facts are recorded as
`sidecar-bind-address-unenforced`, `sidecar-connect-address-unenforced`, and
`sidecar-udp-unmediated`. Qualification must name any additional mechanism
that narrows them. Without one, no posture claims address-level confinement.

The sidecar's need to parse hostile traffic is not a reason to run that parser
inside the trusted supervisor. A sidecar confinement failure refuses witness
startup. It does not fall back to in-process capture.

#### 3.6.3 Records and residuals

The attempt records the child and sidecar confinement separately: platform,
mechanism, profile or ruleset digest, exact endpoint, resolved writable roots,
self-test results, producer qualification identity, and every residual above.
An endpoint exception does not erase spec 004 section 3.18 rule 12's existing
provider-configuration, Mach-service, activation, or host-listener residuals.
The new Linux endpoint residuals remain visible beside them.

### 3.7 Witness posture and policy

Every attempt created under this contract records exactly one posture. Readers
also expose one compatibility-only rendering for attempts that predate it:

| Posture | Meaning |
|---|---|
| `witnessed` | The bound sidecar finished, required artifacts passed integrity checks, and capture is recorded as complete. This is not acceptance. |
| `witness-not-requested` | The task and policy did not request witness evidence. |
| `witness-unavailable` | Witnessing was requested but the exact producer or supported platform mechanism was unavailable before child spawn. |
| `witness-failed` | A started sidecar or its protocol failed, including when the process exits before reporting ready. |
| `witness-incomplete` | A terminal result exists and names incomplete capture or gaps. |
| `witness-required-and-missing` | Applicable task or acceptance policy required witness evidence and no admissible evidence exists. |
| `witness-unqualified` | Evidence exists, but the producer, interface, confinement, integrity, or qualification identity is not one the policy admits. |
| `not-recorded` | The attempt predates this contract and contains no witness-posture field. A new attempt never records this value. |

Policy, not wire-witness, decides whether `witness-unavailable`,
`witness-failed`, `witness-incomplete`, `witness-required-and-missing`, or
`witness-unqualified` refuses acceptance. Optional-by-default is the proposed
policy posture. A later task may require witness evidence explicitly. A run
without evidence remains accurately labeled and is never retroactively
described as witnessed.

## 4. Observable negative cases

| Case | Required result |
|---|---|
| Producer version resolves but interface digest differs | Refuse witness startup; do not select a different executable. |
| Sidecar message changes `run_id`, `attempt`, or `effect_id` | Protocol finding; it closes no effect and binds no evidence. |
| Child announces a matching header | Ignored for binding. |
| Sidecar reports two endpoints | Refuse child spawn and close or reconcile the sidecar effect with the gap named. |
| Endpoint is wildcard or non-loopback | Refuse child spawn. |
| Sidecar reaches terminal without a capture digest | Record explicit absence or gap; never synthesize a digest. |
| Sidecar exits before ready | Record `witness-failed`, or retain an open effect if no outcome is durable; never render the started process as unavailable. |
| Sidecar exits after ready | Record `witness-failed` or retain an open effect if no outcome is durable; never infer success from child completion. |
| CA private key appears in a file or protocol field | Refuse the attempt and record the custody violation. |
| Linux record omits an address or UDP residual | The posture is unqualified and cannot be rendered as enforced. |
| Witness evidence is absent on a task that did not request it | `witness-not-requested`; the absence alone does not refuse acceptance. |
| Witness evidence is absent on a task that requires it | `witness-required-and-missing`; policy refuses acceptance. |
| Witness reports complete capture | Testimony only; it does not establish provider use, model compliance, correctness, or acceptance. |

## 5. Compatibility and adoption

This is an additive protocol-major-compatible Statecraft amendment but an
authority change to specs 003 and 004. Existing attempts have no witness
posture and render it as `not-recorded`, never `witness-not-requested`.
Existing unwitnessed attempts are not re-judged. A Statecraft release may adopt
this contract only with an exact released wire-witness identity, current
interface pin, compatibility fixtures, macOS and Linux confinement
qualification, and rollback evidence.

## 6. Out of scope

- Implementing the sidecar, evidence admission, or a wire-aware acceptance
  policy.
- A runtime plugin system, arbitrary sidecars, multiple witnesses, transparent
  host-wide proxying, or a general loopback grant.
- Binding by time, PID, child headers, connection order, filesystem timing, or
  log proximity.
- Persisting a CA private key or captured credential-bearing traffic.
- Deciding that a capture proves model behavior, correctness, acceptance, or
  provider qualification.
- Provider traffic, credential inspection, spend, remote administration,
  publication, release, or deployment.

## 7. Decisions recorded during implementation

**2026-10-17: the adopted producer is wire-witness 0.1.0.** Its release
record, `qualification/0.1.0/release-notes.md` at wire-witness commit
`3a65a1f`, supplies section 3.1's seven facts, written once as the constant
`ADOPTED` in `crates/statecraft-adapter/src/witness/ledger.rs`. Three targets
are qualified (`aarch64-apple-darwin`, `aarch64-unknown-linux-gnu`,
`x86_64-unknown-linux-gnu`); every other target is `witness-unavailable`. The
rollback identity is `none`, because no earlier release claims interface major
1: rolling back removes the adoption. The interface pins in the frontmatter are
unchanged, and the release's section digests equal them, which a unit test
checks against this file.

**2026-10-17: a producer is verified by the digest of the one path it is
given.** Verification reads an absolute path to a regular file, never a
symlink, and compares its `sha256` with the ledger's for the running target.
A mismatch refuses; nothing is searched for on `PATH` or anywhere else.

**2026-10-17: `witness-required-and-missing` names a requirement the task did
not act on.** Section 3.7 records one posture, and section 4 requires a
sidecar that exits before `ready` to read `witness-failed`, never as anything
else. So a requested witness that is unavailable, failed or incomplete keeps
that posture even when policy requires evidence, and the requirement refuses
acceptance for every posture but `witnessed`. `witness-required-and-missing`
is the posture of an attempt whose policy required evidence while its task
requested no capture, so no sidecar ran.

**2026-10-17: a closing outcome with no terminal message names why no digest
exists.** The reason is `sidecar-exited-before-ready` or `sidecar-stopped`;
completion is `unknown` and attestation `unknown`, because wire-witness 0.1.0
reports no attestation identity.

**2026-10-17: any protocol finding makes the attempt `witness-failed`.**
Section 3.7 calls `witnessed` a bound sidecar that finished; testimony from a
sidecar that also sent an unbound, duplicate, late or malformed message is not
that, even when its first terminal message reports complete capture. The
findings are kept, in order, in the closing outcome.

**2026-10-17: the sidecar's termination words.** `finished` is an exit status
of zero after a terminal message; `stopped` is an exit with no terminal message
after the supervisor closed stdin, which the producer's spec calls
`sidecar-stopped`; `killed` is a sidecar that outlived its grace period or was
stopped for a custody violation or a refused `ready`; any other exit is
`failed`. Stderr is discarded: the producer's diagnostics are not protocol
evidence and this product does not redact them.

**2026-10-17: the sidecar effect's identity is `<run>/<attempt>/witness-sidecar`.**
Unique within a run because the attempt number is, and new on every retry. Its
intent and outcome carry the subject `witness-sidecar`, which no attempt fold
reads as an attempt.

**2026-10-17: the child's witness endpoint is `127.0.0.1` only.** Section 3.3
permits a loopback endpoint; this product reserves an IPv4 one, so the macOS
exception is one `localhost:<port>` rule after the loopback denial, followed by
a `network-bind` denial because the child may not listen, and the
Linux exception is one Landlock connect rule on that port. A `::1`, wildcard,
port 0 or port 443 endpoint is refused at admission. The fixed probe adds
`witnessEndpointConnect` and `witnessListenerDenied` everywhere, and
`witnessNonLoopbackDenied` on macOS,
whose target is TEST-NET-1 on the endpoint's port; `loopbackDenied` is the
refusal on another loopback port, so its port may not be the endpoint's. The
Linux record names `loopback-address-unenforced` with the port. A record
without an endpoint has no `witnessEndpoint` member and is unchanged.

**2026-10-17: the sidecar's confinement is the protected-evidence boundary in a
sidecar role.** It reuses spec 004's mechanism and policy shape: the caller
names the evidence, authority and operator-checkout roots inaccessible and the
sidecar's per-attempt area readable and writable, so the process-route, signal
and Mach-service denials are the child's. Networking differs: on macOS the
profile allows bind and inbound only on `localhost:<port>` and outbound TCP
only to the allowlist's ports, which replace the fixed 443, with no loopback
route; on Linux the Landlock ruleset grants bind on the endpoint's port and
connect only to the allowlist's ports, and the record names
`sidecar-bind-address-unenforced`, `sidecar-connect-address-unenforced` and
`sidecar-udp-unmediated`, because no additional mechanism narrows them. The
record carries `sidecarOutboundPorts`, which marks it as the sidecar's. Its
fixed probe requires the home, records and checkout sentinels unreadable and
unwritable, a write and removal in the area, `sidecarEndpointBind`,
`sidecarOtherListenerDenied` and `sidecarDisallowedOutboundDenied` (TEST-NET-1
on port 9), beside the existing Unix-socket, signal and descriptor checks and,
on Linux, the socket-family, `io_uring`, handle and descriptor checks. The
sidecar is started only through a boundary that is its own; a child boundary
refuses.

**2026-10-17: the posture is written with the attempt's outcome.** Every
attempt outcome carries `witnessPosture`; an attempt that started no sidecar
records `witness-not-requested`, which is what requesting none is. The fold
reads it with the outcome, once. `run list` and `run show` expose one posture
per attempt and render `not-recorded` for an outcome without the member, an
attempt still live, or a word section 3.7 does not name. An attempt whose
outcome is never written, because it was reconciled as interrupted, has no
posture recorded and renders `not-recorded` for the same reason; nothing
writes that word.

**2026-10-17: the producer has one fixed home path, verified by digest only.**
The operator places the released executable at
`<home>/producers/wire-witness/0.1.0/<target>/wire-witness`; `locate` verifies
that one path against the ledger and never downloads, installs, or tries
another. An unqualified platform, an absent or non-regular file, or a foreign
digest is `witness-unavailable` before spawn. The sidecar's policy makes that
directory alone readable outside its area, so it can execute its producer and
nothing else under the home.

**2026-10-17: the sidecar area is `witness/` in the attempt's exchange
directory.** Section 3.5 supplies the child the certificate path from the bound
ready message, so the area sits in the one root the child may already read and
never write; the sidecar's output directory, `witness/capture`, holds the
certificate, and `witness/tmp` is its temporary directory. The supervisor
creates `witness/` and `witness/tmp` private before the sidecar starts, and an
existing area refuses; the sidecar creates `witness/capture` itself, because
the protocol requires its output directory not to exist. The child can read what the sidecar retains there and can write none
of it; the sidecar can write nothing else.

**2026-10-17: the child's endpoint is reserved before the child is admitted.**
The child's admission precedes the sidecar, and its self-test must connect to
the endpoint, so a witnessed admission binds a loopback listener on an
ephemeral port, prepares the child's boundary for that port, and holds the
listener through the self-test. The supervisor releases it only for the sidecar
to bind; until the sidecar reports ready on it, a retest fails. A process that
takes the port in between makes the sidecar's bind fail, which section 4 names
as `witness-failed`, and never reaches the child.

**2026-10-18: on macOS the sidecar reads the system's root bundle.** The
released producer trusts only system roots for provider TLS, and its TLS
library asks the platform's trust services for them, through Mach lookups the
sidecar's confinement refuses as it does the child's. Measured with wire-witness
0.1.0, that refusal exits the sidecar before ready as
`attempt-preparation-failed`. The supervisor sets
`SSL_CERT_FILE=/etc/ssl/cert.pem` in the sidecar's environment, which the
library reads instead, so no Mach service is allowed. The residual: a root an
operator added to a keychain, or a trust setting changed there, is not honored
by the sidecar. On Linux the library reads the system's bundle from files and
no variable is set; that route is not yet measured with the released producer.

**2026-10-18: the sidecar's admission binds the endpoint first.** This
clarifies the 2026-10-17 entry on the child's endpoint and changes no section 4
word. The sidecar's admission self-test binds the endpoint before the sidecar
does, so the supervisor releases the child's listener before that admission.
A process that takes the port during the admission fails the sidecar's
confinement, which section 4's `witness-unavailable` row covers because no
sidecar process ran, as the entry on a witness that cannot start already
records; the `witness-failed` bind failure of the 2026-10-17 entry is a port
taken after the admission. Neither reaches the child.

**2026-10-17: witnessing is requested on the run.** The owner decided that
`statecraft run <path> <spec-id> --witness` requests capture for that attempt
and `--require-witness` also requires it; no flag is the optional-by-default
posture. Every attempt outcome records `witnessRequired` beside
`witnessPosture`, which is what spec 014's acceptance policy reads; this spec
records the requirement and does not refuse acceptance itself. A retry is a new
`run` and states its own request.

**2026-10-17: what a requested witness does when it cannot start.** A producer
that is absent, foreign, or unqualified for the platform reserves no endpoint,
and the child runs unwitnessed as `witness-unavailable`. Once an endpoint is
reserved, any later failure refuses the child under the guard `witness`: a
sidecar confinement that does not admit, an effect intent that cannot be
written, a sidecar that cannot be spawned, exits before ready, or reports a
ready that does not validate, or a child boundary that fails its retest against
the listening sidecar. Each closes the effect when its intent was written and
records `witness-unavailable` if no sidecar process ran and `witness-failed` if
one did. An attempt refused for another reason before the sidecar started
records `witness-unavailable` when witnessing was requested.

**2026-10-17: the child's route and the sidecar's life in the launch.** The
child is given `HTTPS_PROXY=http://<endpoint>` and `NODE_EXTRA_CA_CERTS=<the
ready message's certificate path>`, both from the validated ready message and
named in the provider adapter, which also names the capture allowlist
(`api.anthropic.com:443`, family `anthropic`, `http/1.1` and `sse`) and the
sidecar's outbound port, 443. Every other authority is tunneled unread by the
producer. During the child, each provider event first reads the sidecar's
protocol without blocking, and a custody violation stops the child and the
sidecar. Custody ends after the child and its object import, whose retest
connects to the endpoint the sidecar still holds. A record change that leaves
the attempt live stops the sidecar and leaves its effect open, like the
attempt. On Linux a sidecar record without its three address and UDP
residuals is not qualified.

**2026-10-21: on Linux the sidecar reads the system's bundle from files,
measured.** This completes the 2026-10-18 entry, which left the Linux route
unmeasured. The released producer builds its provider trust from the system's
roots before it reports ready and refuses an empty set, so a sidecar that
reports ready has read at least one root. Measured with the released
`aarch64-unknown-linux-gnu` executable of wire-witness 0.1.0 (digest equal to
the ledger's) on Debian bookworm, kernel 7.0.14, under this product's Landlock
ruleset with no trust variable set: `witness_run`'s released-producer test
reached ready and finished, so the sidecar read
`/etc/ssl/certs/ca-certificates.crt` through its confinement. No variable is
added on Linux. The `x86_64-unknown-linux-gnu` executable is not measured
live; hosted CI runs the same confinement with a fixture producer only.

**2026-10-21: macOS and Linux qualification and rollback evidence (section
5).** Qualification on this product's side is the verification commands below
run on each platform with the released producer named: on macOS 26.5.1
(`aarch64-apple-darwin`) and on Linux (`aarch64-unknown-linux-gnu`, as above),
the admission, endpoint, sidecar-confinement and run tests passed, the
released-producer run included, with the child and sidecar self-tests the
section 3.6 records name. The producer's own qualification is its release
record, cited in the 2026-10-17 adoption entry. Rollback is removing the
adoption, since the ledger's rollback identity is `none`: a run whose producer
is absent, foreign, or unqualified for the platform records
`witness-unavailable` and runs the child unwitnessed, an unflagged run records
`witness-not-requested` with no proxy, and an attempt that predates the
contract renders `not-recorded`, each covered by the same commands. Nothing
earlier is re-judged.

**2026-10-21: owner decision, the flip carries the ready-timeout residual.**
The owner decided on 2026-10-20 that this spec is complete with one residual
recorded here. The supervisor allows a sidecar 20 seconds from spawn to report
ready. On macOS, while `syspolicyd` assesses a freshly copied producer, the
process can start late enough that the released-producer test fails with
`ready-timeout`, and passes when run alone; the posture recorded is
`witness-failed`, which is accurate, and nothing is weakened. A follow-up spec
starts the timeout when the process starts rather than at spawn and measures
the Linux route too. Until it lands, a `ready-timeout` under assessment load is
this residual, not a defect of spec 014 or of the producer.

**2026-12-23 (implementation): the endpoint tests take turns.** The tests in
`crates/statecraft-cli/tests/witness_admission.rs` choose an endpoint by
binding port 0 and letting it go. On Linux in CI another test of the same
process was given that port before the sidecar's admission bound it, and the
self-test refused the endpoint as held. They now run one at a time. No
requirement and no product code changes.

## Verification

Implementation acceptance is the offline matrix of sections 3 and 4 in the
owning crates, run through `make verify SPEC=013`, under the real confinement
of the platform it runs on and with a fixture producer. No live provider,
secret, or metered activity is part of it.

```verify:cli
cargo test -p statecraft-adapter --lib witness
cargo test -p statecraft-adapter --test witness_sidecar
cargo test -p statecraft-adapter-claude-code --lib witness
cargo test -p statecraft-home --lib witness
cargo test -p statecraft-run --lib witness_posture
cargo test -p statecraft-cli --lib witness
cargo test -p statecraft-cli --test witness_admission
cargo test -p statecraft-cli --test witness_endpoint
cargo test -p statecraft-cli --test witness_sidecar_confinement
cargo test -p statecraft-cli --test witness_run
```

The last command also runs the released producer end to end when
`STATECRAFT_TEST_WIRE_WITNESS` names its executable for the running target,
and says it skipped otherwise; section 7's 2026-10-21 entries record where that
was measured. These commands establish the supervision, the confinement and
the posture. They do not establish that a capture proves provider use, model
behavior, correctness or acceptance (section 6).

Review before ratification used the repository gate, code gate, coupling gate, relationship report,
and exact interface verification against wire-witness commit
`f701a7b51e492ec98bf6b160bfd3e3f8bdf7990d`. Those checks establish corpus and
reference consistency only.

Registry completeness requires the generated entries
`.statecraft/derived/codebase-index/by-spec/013-supervised-wire-witness.json`
and
`.statecraft/derived/spec-registry/by-spec/013-supervised-wire-witness.json`.
Every change to this spec commits both results from the pinned `make refresh`, and the
gate must report the codebase index and spec registry fresh.
The AI review policy excludes `.statecraft/derived` from its authored-diff
input. Absence from that filtered path list is therefore not evidence of
absence from the exact head; the exact-head governance gate establishes the
presence and freshness of compiler output.
