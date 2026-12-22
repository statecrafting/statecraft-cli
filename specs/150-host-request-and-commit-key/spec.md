---
id: "150-host-request-and-commit-key"
title: "A host signs its requests to the cell under a host.request domain the cell checks within a replay window, and signs agent-branch commits with a separate commit-signing key the owner root enrols, never with its host key"
status: approved
implementation: complete
created: "2026-12-12"
summary: >
  Amends spec 127. The platform's design 12 (agent delegation), adopted
  2026-12-11, makes a delegation a possession, not a bearer: each request
  under a delegation chain is signed by the host key the Execution block
  names, under a new closed signing domain, host.request, which an amending
  spec of this repository adds to spec 127's domains, and the cell refuses a
  revoked host and a request outside its replay window. The same design has
  commits on agent branches signed by a separate commit-signing key,
  enrolled under the owner root as its own entry kind in root set version 3,
  never by the host key or its seed. This spec states both for spec 127.
  Nothing is built before it is ratified, and no delegated submission is
  admitted until the design's acceptance contract (G-09's later contract)
  is ratified.
amends:
  - "127-host-signing-key"
extends:
  # The host.request domain and the request's signed bytes, the commit-key
  # entry kind with its two owner-root domains in root set version 3, and
  # the commit signature in Git's SSH signature format.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  # Two test fixtures that build a version 3 root set name its two new
  # optional members.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "005-acceptance-and-evidence"
  - "035-offline-issuer-contract"
  - "036-offline-issuer-verbs"
  - "127-host-signing-key"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The closed domain list gains host.request, a third domain the host key signs under beside spec 127's two; a signature under host.request fails under every other domain, and a signature under any other domain fails under host.request."
    anchor: "3-1-the-host-request-domain"
  - id: "R-2"
    kind: requirement
    text: "A request the host makes to the cell under a delegation's Execution block is signed under host.request by the host's current key, the key that Execution block names; the signed bytes include the instant the host signed them and a nonce, so the cell can refuse a request outside its replay window or repeating a nonce from that host, and cover the request's `claimed` member (provider, account, model?), at least through the body's digest; the host neither sets nor widens that window."
    anchor: "3-2-what-a-request-signature-carries"
  - id: "R-3"
    kind: requirement
    text: "A host holds a commit-signing key separate from its spec 127 host key: a distinct Ed25519 key, never derived from or stored as the host seed, enrolled under the owner root as its own entry kind in root set version 3; a commit on an agent branch is signed by that key only, the host key never signs a commit, and the commit-signing key never signs under a host domain or host.request."
    anchor: "3-3-the-commit-signing-key"
  - id: "I-1"
    kind: invariant
    text: "Spec 127's run-record signing, its signature line, its verifier table and its custody rules are unchanged; a root set of version 2 reads as before; no delegated submission is admitted by this spec; nothing here claims that GitHub shows a commit signature as verified."
    anchor: "3-5-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "From test-only seeds: a request signed under host.request verifies under it and fails under host.run-record, host.run-record-segment and every issuer and enrolment domain, and a run-record signature fails under host.request; the signed request bytes carry the signing instant and a nonce and cover the request's `claimed` member, so changing either fails verification; a commit-signing key enrolled under the owner root in a version 3 root set is eligible for commit signing and not in scope host or platform; a commit-signing key equal to the host key is refused at enrolment; an agent-branch commit carries a signature by the commit-signing key and none by the host key."
    anchor: "verification"
    inputs:
      - "crates/statecraft-envelope/src/sign.rs"
      - "crates/statecraft-envelope/src/host.rs"
      - "crates/statecraft-envelope/src/issuer.rs"
---

# 150: The host.request domain and a separate commit-signing key

## 1. Purpose

Spec 127 gives a host one Ed25519 key, signing its run-record records and
segments under two host domains only (section 3.3 rule 2), trusted by a cell
once an owner root enrols it in a root set of version 3 (section 3.5). Its
section 4 leaves signing commits out of scope.

The platform's design 12 (agent delegation), adopted 2026-12-11,
statecrafting/statecraft #160 (894672d), needs two more things of a host:

- **Possession, not bearing** (its section "Delegation chain"): the
  Execution block names the host's enrolled key, and each request under the
  chain is signed by that key under a new closed signing domain,
  `host.request`, "which an amending statecraft-cli spec adds to 127's
  domains". The cell checks the signature against the root set's host
  enrolments, refuses a revoked host, and refuses a request outside its
  replay window. A copied chain is then useless off its host unless the
  host's seed is also taken.
- **Commits** (its section "GitHub projection", and the owner's call 6): a
  commit on an agent branch is signed by the host's enrolled commit-signing
  key, a separate key enrolled under the owner root as its own entry kind
  in root set version 3, never the host's 127 seed. Commits are not signed
  by the host key.

Its "Effect on the corpus" leaves both, and the replay window the cell
enforces, to this repository's amending spec of 127. This is that spec.

## 2. Territory

This spec establishes no file. The implementing change lands in
`crates/statecraft-envelope/` (spec 005: the domain constant, the request
preimage and the root set's new entry kind) and `crates/statecraft-cli/`
(spec 006: commit-key custody and the signing step), declaring its additive
`extends` edges; a draft declares none.

## 3. Behavior

### 3.1 The host.request domain

1. Spec 127 section 3.3 rule 2's table gains one row: `DOMAIN_HOST_REQUEST`,
   domain `host.request`, over a request's signed bytes (section 3.2). The
   preimage is spec 005's family construction, unchanged.
2. "A host key signs under these two domains only" becomes three. A
   signature under `host.request` fails under every other domain, and one
   under any other domain fails under `host.request` (R-1).
3. The key that signs is spec 127's current host key, with spec 127 section
   3.2's custody and usability rules unchanged. An unusable key signs no
   request; the request is not sent unsigned in its place.

### 3.2 What a request signature carries

1. Under a delegation, each request the host makes to the cell (design 12's
   closed list: revision registration, evidence intake, and the host's own
   hub calls) is signed under `host.request` by the key the Execution block
   names (R-2). Whether the platform admits the same signature on a bound
   host's hub calls outside a delegation is cli draft 149's section 6
   item 6.
2. The signed bytes include the instant the host signed them and a nonce.
   The cell refuses a request outside its replay window, at most 5 minutes
   with at most 60 seconds of clock skew, and one repeating a nonce it has
   seen from that host within the window (platform 017 B-2, O-8); the
   window is the cell's, and the host neither sets nor widens it.
3. The signed bytes cover the request's `claimed` member, the provider,
   the opaque account label and the optional model the host states, at
   least through the body's digest: platform 019 section 3.2 has the host
   state and sign `claimed` on the request, and the cell verifies the
   signature, not the claim. Which other members the signed bytes hold is
   section 6 item 1.
4. The cell's checks (the signature against the root set's host
   enrolments, a revoked host, the chain, the closed list, the window, the
   nonce) are the platform's. A host-side check is advisory only, as
   design 12 says of verification on a host.

### 3.3 The commit-signing key

1. A host holds a commit-signing key: an Ed25519 key distinct from its
   spec 127 host key, never derived from the host seed and never stored as
   it (R-3).
2. It is enrolled under the owner root as its own entry kind in root set
   version 3, beside spec 127's host enrolments. A commit-signing key is
   never eligible in scope `host` or `platform`, and a host key, an issuer
   key or an owner root is never enrolled as a commit-signing key. How the
   entry kind sits in the root set is section 6 item 3.
3. A commit on an agent branch is signed by the commit-signing key only.
   The host key never signs a commit, and the commit-signing key never
   signs under a host domain or `host.request`.
4. The commit carries the Agent App's bot identity and no delegation
   trailer (design 12 dropped `Statecraft-Delegation:`); the delegation is
   in `via` and the cell's record. Whether GitHub shows the signature as
   verified is not claimed.

### 3.4 What this changes in spec 127

- Section 3.3 rule 2: a third domain, `host.request`.
- Section 3.5 rule 4 and R-6 (root set version 3 "extends version 2 by
  exactly two members"): the commit-signing key's entry kind is added.
- Section 4: "Signing ... commits" is out of scope except an agent-branch
  commit signed by the commit-signing key.
- Section 5's lift of `F-03` "for this purpose only" covers neither
  purpose; section 6 item 6 asks for its extension.

### 3.5 What does not change

Spec 127's run-record and segment signing, the signature line, the
verifier table of its section 3.6, key custody and rotation of the host
key, and records without a signature. A root set of version 2 reads as
before and enrols no key. No delegated submission is admitted by this
spec: design 12 keeps the non-human block until its acceptance contract
(G-09's later contract) is ratified.

## 4. Out of scope

- The delegation chain, its encoding, the closed list of operations and
  their routes (design 12; platform specs 004, 009 and 013 amendments).
- The cell's verification of a request and its window length (platform).
- Which requests a bound host signs outside a delegation (cli draft 149).
- The GitHub App, its installation token and the branch-prefix check.
- Custody of either key in the Keychain or hardware (spec 127 section 5).

## 5. Resolved decisions

**2026-12-11 (owner, at the ratification of design 12): the request domain
and a separate commit key.** The platform's design 12 (agent delegation),
adopted 2026-12-11, statecrafting/statecraft #160 (894672d), the owner's
call 6: host keys stay enrolled under the owner root by spec 127, with no
hub host-key registry; new work is the `host.request` signing domain and a
separate enrolled commit-signing key; commits are not signed by the host
key.

**2026-12-16: the request signature carries what the platform checks.**
Platform 017 B-2 has the cell refuse a `host.request` outside a replay
window of at most 5 minutes with at most 60 seconds of skew, or repeating
a nonce from that host within the window (O-8 fixes those values as hard
caps), and 019 section 3.2 has the host sign the `claimed` member it
states. R-2, section 3.2 and V-1 therefore put a nonce in the signed bytes
and cover `claimed`, at least through the body's digest.

**2026-12-16 (owner's decision): ratified with every section 6
recommendation.**

1. The signed bytes of a request are a canonical DAG-CBOR map of method,
   path, the body's SHA-256, host id, key id, the signing instant, the
   nonce, and the chain digest when a delegation authorizes it, defined in
   `statecraft-envelope`; `claimed` travels in the body, so its digest
   covers it.
2. A random 128-bit nonce joins the signed bytes, and the cell refuses a
   nonce it has seen from that host within the window (platform 017 B-2,
   O-8).
3. Root set version 3 gains two optional members,
   `commit_key_enrolments` and `commit_key_revocations`, under their own
   owner-root domains and read as empty when absent, so every version 3
   document already signed verifies unchanged; spec 127's R-6 is amended
   accordingly.
4. A commit signature uses Git's SSH signature format, verified against an
   allowed-signers list derived from the root set's commit-key enrolments.
5. The commit-signing seed sits in the host directory under spec 127's
   custody rules, and only the verb that writes the agent branch for
   delivery, outside supervision, signs.
6. `F-03`'s 2026-12-09 lift is to extend to a host's `host.request`
   signatures and its commit-signing key. That extension is an authority
   change proposed on its own (#787), in the founding decision record's
   section 5 and spec 001 section 5; this ratification depends on it and
   lands after it. Other signing stays deferred.

**2026-12-17: the request's members, encoded.** The digests, the key id
and the nonce are byte strings; `signed_at` is an integer of milliseconds
since the Unix epoch; `method` is an uppercase token and `path` an
absolute path of visible ASCII. `chain_digest` is 32 bytes the platform
names and this crate does not compute. A host-side window check caps the
window at 5 minutes and the skew at 60 seconds, whatever it is asked.

**2026-12-17: the commit-key entry kind.** An enrolment is
`{host_id, public_key, scope: "commit", not_before, not_after?}` and a
revocation `{host_id, key, since, reason}`, signed under
`trust.commit-key-enrolment` and `trust.commit-key-revocation`. An optional
member keeps whether it was present, so an absent one and an empty one
digest differently and neither changes a set signed before this spec.
The allowed-signers list names each unrevoked key with its host id as the
principal; a revoked key is left out whole.

**2026-12-17: custody, verbs and the agent branch.** The commit-signing
seed sits in `commit-keys/` in the host directory, in the shapes and
modes of spec 127's `keys/`; `host commit-key init`, `show` and `request`
create it, report it and write its enrolment payload, and `init` needs the
host id `host key init` made. A current key equal to any host key of this
host is unusable. The agent branch is the run branch `land open` writes:
with a usable commit key, its delivery and completion commits are written
unsigned by Git and signed by that key alone; with none, spec 082's rule
holds; with an unusable one, nothing is committed. No verb signs a request
yet, since no delegated submission is admitted and draft 149 decides the
rest; `sign_request` is the one signer such a caller uses.

**2026-12-22: the platform's header vector, pinned.** The platform fixed how
a request travels: `Statecraft-Host-Request` is the unpadded base64url of
the canonical bytes, a dot, and that of the signature over the family
preimage; the value is at most 4096 bytes, and on a delegation route
`chain_digest` is required and is the BLAKE3-256 of the presented chain's
bytes (platform 017 B-2, statecrafting/statecraft #284, 0ecb4859). Its
vector `host-request-header-v1.json` is copied byte for byte, sha256
`882e22850794cb8adf3af56358fa8f4115aca80ff3532c28d8c9bd28a0f95ebe`, and
`tests/host_request.rs` checks that all 17 cases give its word and that
this crate signs its three valid headers to the same bytes. The nonce cache
and the body cap are the cell's and are not checked here. No requirement
changes and no verb sends the header yet.

## 6. Open for the owner

1. **The signed bytes of a request.** Closed by the owner on 2026-12-16
   (section 5). Design 12 fixes the domain, not the
   bytes. Recommendation: a canonical DAG-CBOR map of method, path, the
   body's SHA-256, host id, key id, the signing instant, the nonce, and
   the chain digest when a delegation authorizes it, defined in
   `statecraft-envelope`, with `claimed` carried in the body so its digest
   covers it (section 3.2 rules 2 and 3); consequence: the platform's
   routes verify that exact map, and a body is bound by digest, never
   re-encoded.
2. **A nonce in the window.** Closed by the owner on 2026-12-16
   (section 5). A signing instant alone lets a captured
   request be replayed inside the window. Recommendation: a random 128-bit
   nonce joins the signed bytes and the cell refuses a nonce it has seen
   within the window; consequence: the cell keeps one window's nonces.
   Platform 017 B-2 and O-8 settle the cell's side: a window of at most 5
   minutes, 60 seconds of skew, and a per-host nonce cache.
3. **The entry kind's place in root set version 3.** Closed by the owner on 2026-12-16
   (section 5). Spec 127, complete,
   fixes version 3 as version 2 plus exactly two members, and a reader
   refuses unknown members. Recommendation: two optional members,
   `commit_key_enrolments` and `commit_key_revocations`, under their own
   owner-root domains, read as empty when absent, so every version 3
   document already signed verifies unchanged; consequence: R-6 of spec
   127 is amended, and a revocation path exists for a commit key. The
   alternative is a version 4.
4. **The commit signature's format.** Closed by the owner on 2026-12-16
   (section 5). Recommendation: Git's SSH signature
   format (`gpg.format ssh`), verified against an allowed-signers list
   derived from the root set's commit-key enrolments; consequence: no
   GPG, and a verifier needs only the pinned root set.
5. **Where signing happens.** Closed by the owner on 2026-12-16
   (section 5). The protected set keeps the host directory
   from a supervised process, so an attempt cannot reach a key there.
   Recommendation: the commit-signing seed sits in the host directory under
   spec 127's custody rules, and only the verb that writes the agent
   branch for delivery, outside supervision, signs; consequence: no key
   material enters an attempt, and a commit the attempt made is signed when
   that verb writes it.
6. **`F-03`.** Closed by the owner on 2026-12-16
   (section 5). It was lifted on 2026-12-09 for run-record signing only.
   Recommendation: the lift is extended at this spec's ratification to a
   host's `host.request` signatures and its commit-signing key, in the
   founding record's section 5 and spec 001 section 5; consequence: other
   signing stays deferred.

## Verification

From test-only seeds: domain separation between `host.request` and every
other domain; the signing instant and a nonce in the signed bytes, and
`claimed` covered by them; a commit-signing key
enrolled in a version 3 root set, refused when it equals the host key; an
agent-branch commit signed by the commit key and not by the host key.

Each line is one command.

```verify:cli
cargo test -p statecraft-envelope --locked --test host_request
cargo test -p statecraft-envelope --locked --test commit_key
cargo test -p statecraft-cli --locked --test host_commit_key
```
