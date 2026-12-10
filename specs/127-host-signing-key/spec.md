---
id: "127-host-signing-key"
title: "A host holds one Ed25519 key in its host directory, signs the exact line bytes of each run-record record beside the chain, and is trusted by a cell only after an owner root enrols it"
status: approved
implementation: in-progress
created: "2026-12-05"
summary: >
  Amends specs 003, 004, 005, 006, 035 and 036, and proposes lifting founding
  deferral F-03 for this one purpose. Platform draft 012 names a host-key
  signer for every host row of the Evidence ledger and finds that no host key
  exists. A host generates one Ed25519 key, held as a seed file with mode 0600
  in ~/.statecraft-host/keys/, which the protected evidence boundary keeps
  from the supervised process. Each record's exact line bytes are signed under
  a host domain when it is appended, and the signature is written beside the
  chain, never inside it, so no record is re-encoded. A cell trusts the key
  only after an owner root signs its enrolment into a pinned root set; until
  then a signature reads pass with issuer trust unknown. Rotation and
  revocation are owner-root records. A record without a signature reads
  unsigned and never fails a read, a fold or a chain verification.
amends:
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "035-offline-issuer-contract"
  - "036-offline-issuer-verbs"
depends_on:
  - "001-boundaries-and-authority"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "007-family-envelope"
  - "035-offline-issuer-contract"
  - "036-offline-issuer-verbs"
extends:
  # The two host signing domains and the two owner-root domains for a host,
  # the signature line and its strict parser, the host enrolment and
  # revocation payloads with their detached signature, root set version 3,
  # and the pure verifier of section 3.6.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  # Signing at append: the signer a chain holds, the signature file beside
  # the chain, and the reader that joins its lines to the chain's records.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # Key custody in the host directory, the signer installed at startup, and
  # the `host key` verbs.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # The host directory among the protected roots of every confinement the
  # launch code assembles, and the one function that resolves it.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "host key init generates one Ed25519 key from the initialized OS random source and writes its seed only to ~/.statecraft-host/keys/<key-id>.seed by exclusive creation with mode 0600 inside a 0700 directory, beside a public record; no verb prints, logs or transmits the seed, and a key file that is a link, not regular, or readable by group or others is never used to sign."
    anchor: "3-2-the-key-and-its-custody"
  - id: "R-2"
    kind: requirement
    text: "The host directory joins the protected set of spec 004 section 3.18 rule 2: nothing in it is readable or writable by a supervised process, by any spelling of its path."
    anchor: "3-2-the-key-and-its-custody"
  - id: "R-3"
    kind: requirement
    text: "When a current host key is usable, every run-record append signs the exact line bytes it writes, without the terminating newline, under the domain host.run-record, and appends the signature line to the chain's signature file only after the record is durable; signing never re-serializes a record and never changes, delays or refuses the record's append."
    anchor: "3-3-what-is-signed"
  - id: "R-4"
    kind: requirement
    text: "A signature line has exactly the members of section 3.4, its payload_digest is SHA-256 over the signed bytes, its key_id is derived from its public_key, and it is submitted beside the record as its own statecraft-cli/host-signature artifact with its line bytes kept exactly."
    anchor: "3-4-the-signature-line-and-where-it-travels"
  - id: "R-5"
    kind: requirement
    text: "statecraft-envelope verifies a host signature purely, from the signed bytes, the signature line, an optional verified root set and an explicit evidence time, and answers signature and issuerTrust with section 3.6's table, issuerTrust pass only for a key an owner root enrolled for that host id and eligible at that time."
    anchor: "3-6-verification"
  - id: "R-6"
    kind: requirement
    text: "Host enrolment and host revocation are owner-root authorizations under their own domains, carried in a root set of schema version 3 that extends version 2 by exactly two members; a host key is never eligible in scope platform and an issuer key or owner root never in scope host."
    anchor: "3-5-enrolment-rotation-and-revocation"
  - id: "R-7"
    kind: requirement
    text: "host key rotate makes a new key current, removes the retired seed and keeps its public record; a retired or revoked key never signs again, and no record is ever signed after the fact."
    anchor: "3-5-enrolment-rotation-and-revocation"
  - id: "I-1"
    kind: invariant
    text: "A record with no signature line reads signature unsigned and issuerTrust unknown; no read, fold, verb or chain verification fails or refuses because a record is unsigned, and only an admission policy that requires a signature may refuse it."
    anchor: "3-7-records-without-a-signature"
  - id: "V-1"
    kind: verification
    text: "From test-only seeds: a chain appended with a key has one signature line per record that verifies against the exact line bytes; a record edited by one byte reads fail; a record appended with no key, or before this spec, reads unsigned and the chain still opens and folds; a signature from an unenrolled key reads pass and unknown; under a version 3 root set the enrolled key reads pass and pass, the same key for another host id fail, and a revoked key fail at and after since and pass before it."
    anchor: "3-6-verification"
    inputs:
      - "crates/statecraft-run/src/record.rs"
      - "crates/statecraft-envelope/src/sign.rs"
      - "crates/statecraft-envelope/src/issuer.rs"
  - id: "V-2"
    kind: verification
    text: "A supervised process cannot read or write a file in the host directory; host key init refuses an existing key and an unsafe directory; an unsafe seed signs nothing and the append still succeeds; issuer-sign and issuer-verify accept host-enrolment and host-revocation with 036's confirmation and pin rules."
    anchor: "3-2-the-key-and-its-custody"
    inputs:
      - "crates/statecraft-cli/src/trust.rs"
---

# 127: A host signing key

## 1. Purpose

Canvas row covered: the Evidence screen's "Signer per record: passkey, host
key, CI key", the **host key** part. Platform draft 012 (evidence record
kinds) gives every ledger row a signer and expects scheme `host-key` for every
run-record record, receipt and segment a host submits (its B-8). Its B-9
finds that "no host signing key exists", reports every host row `unsigned`,
and names the missing surface: "Host signing key and its custody:
statecraft-cli, lifting `F-03`". Its open item 3 recommends one Ed25519 key
per host in host custody, signing each record's line bytes, enrolled in the
cell's root set with a host scope under platform 004 B-5.

Founding deferral `F-03` defers "signing, key custody and trust-root
enrollment", reopened by "an external consumer that requires a signed
record". Platform 012's ledger is that consumer. Every spec that cites `F-03`
(001 section 5, 038 sections 1 and 4, 039 section 3.1, 057 sections 1, 3.4
and 4, 091 section 3.5) records it as unchanged; this spec is the first to
lift it, for one purpose only (section 5, 2026-12-09).

Without a host key, a submitted record proves only that the cell received
those bytes from a bearer of the person's token (platform 003 B-19's honest
verdict). With it, a verifier holding a pinned root set can tell that the
bytes left a host the owner enrolled, unchanged.

Product direction (owner, 2026-11-18/19): machines that run agents are hosts,
execution stays local, host files live in `~/.statecraft-host/`, the hub
folds into the platform cell and uses the cell's identity. Nothing here moves
execution or adds a credential store to the cell.

## 2. Territory

No file is claimed. The work lands in units other specs own, and the
implementation pull request declares the `extends` edges, as spec 102
section 2 records for a draft:

- `crates/statecraft-envelope/` (spec 005): the host domains, the signature
  line's strict parser, root set version 3 and the pure verifier.
- `crates/statecraft-run/` (spec 003): signing at append and the signature
  file beside the chain.
- `crates/statecraft-cli/` (spec 006): key custody, the `host key` verbs, the
  two new kinds of `trust issuer-sign` and `trust issuer-verify` (spec 036's
  custody code already lives there), and the protected-set entry (spec 004's
  boundary is enforced by the launch code in this crate).

## 3. Behavior

### 3.1 Words

- **Host directory**: `~/.statecraft-host/`, mode `0700`, the owner's ruling
  of 2026-11-19 as cli draft 121 section 3.1 states it. Its host id (a UUID,
  platform draft 008 section 3.3) is cli draft 121's. Until 121 lands,
  `host key init` creates the host id by the same rule if it is absent.
- **Host key**: one Ed25519 key pair whose seed is in the host directory.
- **Owner root**: spec 035 section 3.4's offline enrolment authority. Today
  the only one is the interim root of platform 004 section 6, 2026-12-04.

### 3.2 The key and its custody

```
statecraft-cli host key init [--json]
statecraft-cli host key show [--json]
```

1. `host key init` refuses when a current key exists, when the host
   directory or `keys/` exists with group or other permission bits, or on a
   platform without owner-only permissions. Otherwise it takes 32 bytes from
   the initialized OS random source and writes, each by exclusive creation and
   flushed to disk, in `~/.statecraft-host/keys/` (created `0700`):
   `<key-id>.seed` (64 lowercase hex and LF, spec 036 section 3.2's format,
   mode `0600`); `<key-id>.public.json`, exactly `{schema_version: 1,
   host_id, public_key, key_id, created}`; and `current`, the key id and LF,
   written by rename. The key id is spec 035 section 3.1's: BLAKE3-256 of the
   32 public-key bytes, lowercase hex (platform 003 B-2's `KeyId`).
2. The seed is held only in zeroizing buffers and appears in no answer,
   message, log, record or other file. `host key show` answers from the
   public record and the file modes only.
3. A seed file is usable only when it is a regular, non-linked file of
   exactly 65 bytes in the expected format with no group or other bits, in a
   `keys/` directory with no group or other bits, and its key is the one its
   public record names. An unusable key signs nothing; the verb that tried
   reports `host-key-unusable` with the reason, once per invocation, and its
   append proceeds unsigned (section 3.3 rule 4).
4. **Protected set.** Spec 004 section 3.18 rule 2 gains the host directory:
   nothing in it is readable or writable by a supervised process, by any
   spelling of the path that rule lists. This also covers cli draft 121's
   host credential, which today would be readable by an attempt.
5. **Residual (constitution VIII).** Any process of the same OS user outside
   supervision can read the seed. A host signature therefore shows that the
   bytes were signed by a process with that user's access on that host, not
   that the supervisor wrote them. Closing this needs a separate OS principal
   or a hardware-backed key, which section 6 item 3 leaves to the owner.

### 3.3 What is signed

1. **The unit is one record's line bytes**: exactly the bytes `Chain::append`
   writes to the chain file (`crates/statecraft-run/src/record.rs`), without
   the terminating newline. These are the bytes platform draft 012 B-3
   submits and digests (`file-bytes-sha256`), so the signature covers what the
   cell stores and nothing else.
2. The preimage is spec 005's family construction, unchanged:
   `"statecraft-envelope/v1\n" || domain || 0x0a || bytes`. The closed domain
   list gains two constants:

   | Constant | Domain | Bytes |
   |---|---|---|
   | `DOMAIN_HOST_RUN_RECORD` | `host.run-record` | one record's line bytes |
   | `DOMAIN_HOST_RUN_RECORD_SEGMENT` | `host.run-record-segment` | a segment manifest's exact bytes (platform draft 012 B-4), signed by the verb that writes it |

   A host key signs under these two domains only. A signature under either
   fails under every other domain, including the issuer and enrolment domains.
3. The signature is computed over the in-memory line before it is written,
   and never over bytes read back or re-serialized: a `LedgerRecord`
   round-trip through `serde_json` is not guaranteed to reproduce them.
4. **Order and failure.** The record is appended and made durable exactly as
   spec 003 section 3.3 requires. Then, under the same exclusion that
   serializes the chain's appends, the signature line is appended to the
   signature file and flushed. A failure to load the key or to write the
   signature never changes, delays or refuses the record's append; the
   record is then unsigned. A crash between the two leaves the record
   unsigned, which is reported as such and is never an error.
5. **Not chosen: signing the chain head periodically.** Platform draft 012
   submits one artifact per record (B-3) and lets a host withhold records,
   reporting `gap` (B-4). A head signature covers a record only through the
   full bytes of every record between it and the head, so a withheld record
   would leave every earlier submitted record without a verifiable signer,
   and a row's signer (B-8) would depend on rows the cell may not hold. It
   would also leave every record after the last head unsigned until the next
   one. One signature per record has neither defect, and Ed25519 signing
   costs microseconds beside the append's fsync.

### 3.4 The signature line and where it travels

1. Each chain `<home>/records/<key>.jsonl` (spec 003 section 3.3) has one
   signature file, `<home>/record-signatures/<key>.jsonl`, keyed alike. It is
   in a separate directory so that no reader of `records/` (including the
   spelling check of `crate::repository::elsewhere`) sees it.
2. A signature line is JSON with exactly the members below that apply to its
   `domain`, serialized in ascending byte order of their keys (the order of
   this table), with no insignificant whitespace and one LF. Under
   `host.run-record` all eight members are present; under
   `host.run-record-segment` `record_hash` is absent and the other seven are
   present:

   | Member | Value |
   |---|---|
   | `domain` | `host.run-record` or `host.run-record-segment` |
   | `host_id` | the host id, a producer claim checked at enrolment (section 3.6) |
   | `key_id` | derived from `public_key` as in section 3.2 |
   | `payload_digest` | SHA-256, lowercase hex, over the signed bytes |
   | `public_key` | 64 lowercase hex |
   | `record_hash` | the record's attest-ledger `record_hash`; a selector only; `host.run-record` only |
   | `schema_version` | `1` |
   | `signature` | 128 lowercase hex |

   Duplicate or unknown members, a member missing for its domain,
   `record_hash` under `host.run-record-segment`, members out of that order,
   non-canonical hex and any other `schema_version` make the line malformed. The selectors grant no
   authority: verification recomputes `payload_digest` and checks the
   signature over the bytes in hand.
3. **Never inside the record.** A signature over a record's bytes cannot be
   a member of those bytes, and adding one to the payload would change the
   record hash and every later link. The chain file, its records and its
   hashes are unchanged by this spec.
4. **In a submission**, each signature line travels as its own foreign
   artifact in the same submission as the record it signs, against the same
   revision: `evidence_type: "statecraft-cli/host-signature"`,
   `schema_version: "1"`, `construction: "file-bytes-sha256"` over the line
   without its LF. The cell joins it to the record artifact whose digest
   equals its `payload_digest` and nests it under that row (platform draft
   012 B-1). The submitting verb is the parallel draft for run-record
   submission (platform draft 012 section 7, "A verb that submits run records
   and the segment"); this spec fixes only the artifact's profile.

### 3.5 Enrolment, rotation and revocation

```
statecraft-cli host key request --out <path> [--json]
statecraft-cli host key rotate [--json]
statecraft-cli trust issuer-sign --kind host-enrolment|host-revocation ...
statecraft-cli trust issuer-verify --kind host-enrolment|host-revocation ...
```

1. **Payloads**, canonical DAG-CBOR maps with snake_case keys, decoded only
   from bytes that re-encode to themselves (spec 035 section 3.2's rule):
   - host enrolment `{host_id, public_key, scope: "host", not_before,
     not_after?}`, domain `trust.host-enrolment`;
   - host revocation `{host_id, key, since, reason}`, `reason` nonempty,
     domain `trust.host-revocation`.

   Windows are spec 035's `{physical, logical}` and inclusive.
2. `host key request` writes the current key's enrolment payload with
   `not_before` the current time to `--out` by exclusive creation, and
   answers its BLAKE3 payload digest. It reads no seed.
3. The owner signs it on the root's machine with `trust issuer-sign --kind
   host-enrolment`, under every rule of spec 036 section 3.3 (strict decode,
   report, `--confirm` naming the exact digest, then the seed). A host
   enrolment takes no `--identity`, since a host has no `identity.created`
   fact. A host revocation requires `--history-root-set`, and the key it
   names must have a host enrolment there for that host id.
4. **Root set version 3** is version 2 (spec 035 section 3.4) with exactly two
   added members, `host_enrolments` and `host_revocations`, each a list of
   `{root_key_id, payload, signature}`. Every version 2 rule holds. Added
   rules: each item names a pinned owner root that may authorize at the
   event's time (`not_before`, `since`); one enrolment per key; a host id
   may hold several keys, with overlapping windows during rotation; no host
   key is an owner root or an issuer key; each revocation names a key enrolled
   for that host id, at most one per key. The boundary reader (spec 035
   section 3.7) dispatches `3` to this reader; a version 2 document reads as
   before and enrols no host. The digest and the operator pin are spec 035
   sections 3.4 and 3.6, unchanged in kind.
5. `host key rotate` makes a new key current exactly as `init` does, then
   removes the retired seed and keeps its public record. Routine rotation is
   completed by the owner enrolling the new key and revoking the old one with
   `since` the new key's `not_before`. After a compromise, `since` is the
   earliest suspected time. A retired or revoked key never signs again, and
   no record is ever signed after the fact by any key.

### 3.6 Verification

A pure function in `statecraft-envelope` (no file, clock, entropy or
network, spec 035 section 2), given the signed bytes, the signature line or
its absence, an optional verified root set, and an explicit evidence time.
For a record the evidence time is its own `timestamp` (RFC 3339 UTC),
read as physical milliseconds with logical 0.

| Case | `signature` | `issuerTrust` | reason |
|---|---|---|---|
| No signature line | `unsigned` | `unknown` | `unsigned` |
| Line malformed, or `key_id` not derived from `public_key` | `fail` | `unknown` | `malformed-signature` |
| `payload_digest` differs from the bytes | `fail` | `unknown` | `digest-mismatch` |
| Strict Ed25519 verification fails | `fail` | `unknown` | `bad-signature` |
| Verifies; no root set supplied | `pass` | `unknown` | `no-root-set` |
| Verifies; key has no host enrolment in the set | `pass` | `unknown` | `self-anchored` |
| Verifies; enrolled for another host id | `pass` | `fail` | `host-id-mismatch` |
| Verifies; enrolled; time unreadable | `pass` | `unknown` | `evidence-time-unknown` |
| Verifies; revoked, time at or after `since` | `pass` | `fail` | `key-revoked` |
| Verifies; outside the enrolment window | `pass` | `fail` | `key-not-yet-effective` or `key-expired` |
| Verifies; enrolled, in window, not revoked | `pass` | `pass` | none |

This keeps spec 005 section 3.5: `issuerTrust` passes only after a passing
signature against an eligible root, and a key the evidence carries
(`public_key`) never satisfies trust by itself.

`host key verify <target> [--json]` applies the function to one chain on the
host, with no root set, and answers per record and in total: signed and
passing, failing (naming the record), unsigned, and signature lines that
match no record (`orphan`, reported, never an error). It reads the product
home and the host directory's public records only.

### 3.7 Records without a signature

Every record written before this spec, or with no usable key, has no
signature line. It reads `signature: unsigned`, `issuerTrust: unknown`. No
read, fold, verb, `Chain::open` or chain verification fails or refuses
because a record is unsigned, and signatures never enter the fold. Only an
admission policy that requires a signature may refuse such a record (spec 005
section 3.5, `UnsignedOk` and its stricter siblings), which is admission, not
reading. Old records are never signed later.

### 3.8 The amended specs

- 003 section 3.3: the signature file and its order after the append.
- 004 section 3.18 rule 2: the host directory in the protected set.
- 005 sections 3.5 and 3.11: the host domains and verifier in the shared
  crate; "every `signature` as `unsigned`" no longer holds for host-signed
  records. Receipts stay unsigned (section 6, item 4).
- 006: the `host key` verbs. If cli draft 121 is not ratified first, this spec
  introduces the `host` group with these verbs only.
- 035 sections 3.1, 3.2, 3.4 and 3.7: two host domains, two payloads, root set
  version 3.
- 036 sections 3.3 and 3.4: two kinds.

No acceptance command of these specs is replaced; no `amends_verification`.

## 4. Out of scope

- Signing receipts, decisions, commits, releases, entries or attestations.
  Platform 004 B-6's issuer signs the cell's own.
- The human-act signature (platform draft 009) and any reviewer key: platform
  004 B-8 (A-03) is kept; a host key signs host bytes, never a person's act.
- Custody in the macOS Keychain, the Secure Enclave or other hardware.
- Host identity, the hub binding and host credentials (platform draft 008,
  cli draft 121); sender-constrained tokens (platform draft 008 section 5).
- Submitting anything (the run-record submission draft), the cell's verdict
  and ledger (platform draft 012).
- Known contradictions with ratified text: spec 003 section 3.7 and `F-10`
  (one live attempt), platform 005 against spec 082's decision words, and
  `I-08` and `F-08` (memory) are not touched; this spec starts no attempt,
  maps no word and reads no memory. Platform 004 B-8 (A-03) is kept, above.

## 5. Resolved decisions

**2026-12-05: a seed file, not the Keychain.** An unattended loop and the
cli draft 121 worker must sign without a prompt. A Keychain item's access
list binds to the binary's code signature, and this binary is built from
source on each host, so every rebuild either prompts or needs an "allow all"
entry that removes the benefit. Linux hosts have no Keychain, and one custody
path is one thing to test. Spec 036 already specifies and tests seed-file
custody. The confinement that matters against the supervised process is spec
004 section 3.18, which is path-based (R-2).

**2026-12-05: per record, not per head**, for section 3.3 rule 5's reasons.

**2026-12-05: beside the record, as its own artifact.** Changing the shared
`Reference` would alter a type platform 003 B-14 preserves byte for byte; a
separate artifact keeps the signature as exact evidence bytes (constitution
XI) and nests under the row it signs.

**2026-12-05: SHA-256 for `payload_digest`, BLAKE3 for `key_id`.** The digest
equals the record artifact's own reference digest (platform draft 012 B-3),
so the cell joins without recomputing another hash; the key id is the one
platform 003 B-2 and spec 035 already use.

**2026-12-05: enrolment by an owner root, not by the cell.** Platform 004 B-4
forbids reading a root set from the evidence, and B-9 requires explicit
enrolment across the line. A cell that vouched for a host key from a device
grant would be self-anchored. The interim root makes the owner's act a local
command on the operator's Mac.

**2026-12-05: drafts are cited in prose only.** Platform drafts 008, 009 and
012 and cli draft 121 are not on `main`; each gains a `depends_on` edge here
when it is ratified first.

**2026-12-05: no backfill.** Signing an old record now would claim the host
held those bytes at their timestamp, which nothing shows.

**2026-12-05: the retired seed is removed.** Spec 036's "no custody file is
ever deleted" protects an offline root that cannot be regenerated; a host key
is replaceable, and a retired seed left on disk only widens exposure.

**2026-12-09 (owner's decision): `F-03` is lifted for this purpose only.**
Former section 6 item 1. The owner took the recommendation and adopted the
lift with this spec's ratification, as `F-01` was lifted with spec 038. The
founding record's section 5 and spec 001 section 5 carry the entry of
2026-12-09: a host's own Ed25519 key, generated and held in the host
directory, signs the exact bytes of its run-record records and run-record
segments under the two host domains, and is trusted by a cell only when an
owner root enrols it in a pinned root set. Signing anything else, any other
custody, and trust across the platform line without that enrolment stay
deferred.

**2026-12-09 (owner's decision): the owner root enrols hosts.** Former section
6 item 2. The owner took the recommendation: the owner root enrols each host,
as section 3.5 states. Delegation to an operator-held host-enrolment root is
revisited only when hosts outnumber what one person enrols by hand.

**2026-12-09 (owner's decision): Keychain or hardware custody is deferred.**
Former section 6 item 3. The owner took the recommendation: custody stays the
seed file until the app is distributed with a stable code signature (cli draft
121's macOS app); then a Keychain item restricted to that identity, with the
same signature format.

**2026-12-09 (owner's decision): receipts stay unsigned here.** Former section
6 item 4. The owner took the recommendation: signing `statecraft-cli/receipt`
bytes under a third domain is a later amendment of spec 038, once this spec
lands.

**2026-12-10: choices of the envelope part (`crates/statecraft-envelope/src/host.rs`).**
The design was silent on each; none changes a requirement.

- A host id is accepted in one spelling only: the UUID's canonical text
  form, 36 characters, lowercase hexadecimal in groups of 8, 4, 4, 4 and 12
  joined by hyphens. Section 3.4 refuses non-canonical hex in a signature
  line, and a second spelling of one host would make `host-id-mismatch`
  depend on letter case. The same rule holds in both payloads.
- `record_hash` in a signature line is `sha256:` and 64 lowercase
  hexadecimal characters, the form attest-ledger writes. Any other value
  makes the line malformed.
- A signature line is read by parsing it strictly and writing it again: a
  line whose bytes differ from that writing is malformed. This is how member
  order, whitespace and the integer's form are held to one spelling.
- A host enrolment's `not_before` is required, as section 3.5 rule 1 writes
  it without a question mark, and it is the time the owner root's
  authorization is judged at. A host has no identity fact to supply another.
- The detached signature over a host kind is spec 035 section 3.3's record
  with `kind` `host-enrolment` or `host-revocation`. The issuer kinds'
  reader refuses those two words and the host kinds' reader refuses the
  three issuer words, so the closed list of each stays closed.
- A version 3 document is verified whole. Its digest covers
  `host_enrolments` and `host_revocations`, so it is never read as its
  version 2 part, and a version 2 reader refuses it for its two unknown
  members.
- The verifier takes the evidence time as an argument. A record's
  `timestamp` is read by a separate pure function that accepts an RFC 3339
  instant written with `Z` or `+00:00` from 1970 on, truncates a fraction to
  milliseconds, and answers nothing for anything else, which the verifier
  reports as `evidence-time-unknown`.

**2026-12-10: choices of the append part (`crates/statecraft-run/src/host_signature.rs`).**
The design was silent on each; none changes a requirement.

- The signer reaches a chain through a hook installed once for the process
  (`install_signer`; the first call wins), and `Chain::open` reads it.
  `Chain::open` has about 200 call sites, and an argument added to each
  would let one forgotten site append unsigned records without a word. A
  process that installs no signer signs nothing, which is every process
  before this spec. `Chain::sign_with` replaces the signer of one chain, for
  a test or a caller that holds its own.
- `statecraft-run` reads no seed. Custody belongs to the crate that
  implements `RecordSigner` (section 3.2, `crates/statecraft-cli/`); this
  crate hands it the line bytes and the record's hash and writes what comes
  back.
- A reader joins a signature line to its record by the `record_hash`
  selector. The selector grants nothing: the verdict is computed over the
  chain file's own line bytes for that record.
- Four kinds of line join no record and are counted as orphans, never
  reported as an error: a line that does not parse, a line under
  `host.run-record-segment`, a line naming a hash the chain does not hold,
  and each line after the first for one record. The first line for a record
  is the one written when the record was appended, so a later line cannot
  replace it.
- A crash while a signature line is written leaves a line without its LF.
  The next line is then written after an LF of its own, so the torn line
  stays one malformed line (an orphan) and is never the prefix of a good
  one. Its record reads unsigned, as section 3.3 rule 4 states.
- A failed signature write is told to the signer (`write_failed`), which
  owns what the operator is told; the append's answer is unchanged.

**2026-12-10: choices of the custody part (`crates/statecraft-cli/src/host_key.rs`).**
The design was silent on each; none changes a requirement.

- The host directory is `$HOME/.statecraft-host`, with no variable that moves
  it. With no `HOME` there is no host directory: the verbs refuse and nothing
  is signed.
- The host id is kept in `~/.statecraft-host/host-id`, as the UUID's
  canonical text and one LF, written by exclusive creation with mode `0600`.
  It is the file and form the prototype's host worker reads, so a host that
  ran the prototype keeps its id. `host key init` generates a version 4
  UUID when the file is absent. A file that holds anything else is refused
  and never replaced: replacing it would silently change which host the
  next enrolment names.
- The public record is written as its five members in the order section 3.2
  rule 1 lists them, with no insignificant whitespace and one LF, and with
  mode `0600` like every other file in `keys/`. A reader accepts exactly
  those five members, `schema_version` 1, and a `key_id` derived from
  `public_key`.
- A seed file with more than one hard link is unusable. R-1 refuses "a key
  file that is a link"; a second name is a path the `keys/` directory's
  permissions do not govern.
- `host-key-unusable` and its reason are written to standard error, once per
  process, by the first append that finds the key unusable. An absent key
  (no `current` file) is not unusable: nothing is signed and nothing is
  said, which is every host before `host key init`. A signature line that
  could not be written is reported the same way, once, as
  `host-signature-unwritten`.
- `host key init` checks both directories and the absence of a current key
  before it creates anything, so a refusal writes nothing. A key whose
  files could not all be written does not become current, and the files
  this call created for it (the seed first) are removed, so a failed `init`
  or `rotate` leaves no seed that no verb reports. `host key rotate`
  refuses when there is no current key. If the retired seed cannot be
  removed after the new key is current, the verb fails (exit 4) and names
  the file to remove by hand; the new key stays current.
- `host key show` with no key answers `current: null` and exits 0: the
  question was asked and answered. It reports the seed file's mode and never
  opens it.
- `host key verify <path>` reads the chain under the spelling the register
  stores for `<path>`, or the absolute path when it is not registered. It
  exits 1 when any record's signature fails and 0 otherwise; an unsigned
  record and an orphan line are counted and are never a finding.
- The four verbs that read only the host directory (`init`, `show`,
  `request`, `rotate`) are dispatched before the product home is read.

**2026-12-10: choices of the two trust kinds (`crates/statecraft-cli/src/host_trust.rs`).**
The design was silent on each; none changes a requirement.

- A host kind's history is a root set of version 2 or 3; a legacy version 1
  set is refused. `host-enrolment` takes `--history-root-set` as an option
  and is then checked against it before the fields are shown; a version 2
  set enrols no host, so a host revocation against one is refused.
- `--identity` given with a host kind is a usage error (exit 3).
- `issuer-verify` with the eligibility options answers section 3.6's rows
  that follow a passing signature. A `--scope` other than `host` answers
  `fail`, reason `scope-mismatch`, spec 035's word (R-6); a key the set
  does not enrol answers `unknown`, `self-anchored`. Anything but `pass`
  exits 1.

**2026-12-10: choices of the protected-set part (`crates/statecraft-home/src/home.rs`).**
None changes a requirement.

- A confinement's policy is assembled in `crates/statecraft-home/`, not in
  the crate section 2 names, so the entry is made there (both sites, under
  an `extends` edge on spec 002) with the one function that resolves the
  host directory. It is a protected root when it exists; a host without
  one is unchanged.
- On a host with a host directory, the home's `record-signatures/` is
  created before the roots are listed, since an entry first created by a
  later signed append would be readable by that launch's child.

## 6. Open for the owner

1. **Lift `F-03` for this purpose only.** Closed by the owner on 2026-12-09
   (section 5): `F-03` is lifted for this purpose only, as proposed, in the
   founding record's section 5 and spec 001 section 5. Kept as a numbered
   entry so later references stay stable.
2. **Who enrols hosts.** Closed by the owner on 2026-12-09 (section 5): the
   owner root enrols each host. Kept as a numbered entry so later references
   stay stable.
3. **Keychain or hardware custody.** Closed by the owner on 2026-12-09
   (section 5): deferred until the app is distributed with a stable code
   signature. Kept as a numbered entry so later references stay stable.
4. **Receipts.** Closed by the owner on 2026-12-09 (section 5): receipts stay
   unsigned here. Kept as a numbered entry so later references stay stable.
5. **Back-dated signatures after a compromise.** A holder of a stolen key can
   claim a time before `since`. Taken by platform draft 012 (decision of
   2026-12-05): the cell reports `issuerTrust: fail`, reason
   `received-after-revocation`, for a host record it first received after
   the root-set version carrying the revocation, whatever the record's own
   `timestamp` claims. The cell's receipt time is the one time the holder
   does not write, so trust fails rather than reads `unknown`.

## 7. Surfaces

Exist today, verified by reading:

| Surface | Where |
|---|---|
| Family preimage, closed domains, strict verify | spec 005; `crates/statecraft-envelope/src/sign.rs` |
| Root set V2, enrolment, eligibility, pin | spec 035; `crates/statecraft-envelope/src/issuer.rs` (`RootSetV2`, `eligibility`) |
| `trust root-generate`, `issuer-sign`, `issuer-verify` | spec 036; `crates/statecraft-cli/src/trust.rs` |
| The chain and its exact line bytes | spec 003 section 3.3; `crates/statecraft-run/src/record.rs` (`Chain::append`, `chain_path`) |
| Protected set | spec 004 section 3.18 rule 2 |
| Cell root set, root-set change fact | platform 004 B-4, B-5 (V2 adopted by the verdict path, section 6, 2026-12-03) |

Missing, and who should own each:

| Surface | Owner |
|---|---|
| Host domains, signature file, root set version 3, verifier, `host key` verbs, two `issuer-sign` kinds | this spec |
| The host id and the host directory's other contents | cli draft 121 |
| Submitting signature artifacts beside records | the run-record submission draft (platform draft 012 section 7) |
| The cell loading a version 3 root set and recording `trust.root-set-changed` for host enrolments | platform 004 (B-4, B-5) |
| The intake computing `signature` and `issuerTrust` for a host-signed record instead of B-19's fixed `unsigned` | platform 003 (B-17, B-19), through platform draft 012 B-9 |
| Checking that an enrolled host id belongs to the submitting tenant | platform draft 008 (B-6), with platform 004 B-2 |

## Verification

Each line is one command. The first two are the envelope and run halves of
V-1; the next two are custody, the verbs and the two trust kinds; the last
launches a confined child against a host directory (R-2, V-2).

```verify:cli
cargo test -p statecraft-envelope --locked --test host_key
cargo test -p statecraft-run --locked --test host_signature
cargo test -p statecraft-cli --locked --test host_key
cargo test -p statecraft-cli --locked --test host_trust
cargo test -p statecraft-cli --locked --test run_startup the_confined_child_cannot_read_or_change_the_host_directory
```
