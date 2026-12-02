---
id: "075-envelope-dependency-moves"
title: "The envelope moves to ed25519-dalek 3 and action-gate-core 0.3.1, and its closure is restated"
status: approved
implementation: complete
created: "2026-12-01"
summary: >
  Amends 037 section 3.4 and requirement R-3, and one resolved decision of
  014. RUSTSEC-2026-0620 has no fixed curve25519-dalek 4.x release, so the
  envelope moves ed25519-dalek from 2.2.0 to 3.0.0. That removes sha2 0.10
  from the envelope's own closure, which made the three-crate statement of
  037 false under action-gate-core 0.3.0. action-gate-core 0.3.1 is the
  same source on sha2 0.11, the envelope's own sha2. The exact pin moves to
  0.3.1, the three-crate closure holds again, the shipped secret detector's
  identity names 0.3.1, and the dated advisory ignore is removed.
amends:
  - "037-closed-admission-gate"
  - "014-wire-evidence-admission"
extends:
  # The manifest, the closure test and the detector identity live in 005's
  # crate; `amends` does not make this spec an owner of that code.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: corrective }
depends_on:
  - "005-acceptance-and-evidence"
  - "014-wire-evidence-admission"
  - "037-closed-admission-gate"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The envelope depends on action-gate-core exactly 0.3.1 with no default features, the three crates it adds to the envelope's normal closure are action-gate-core 0.3.1, action-gate-types 0.1.0 and canonical-keysort-json 0.1.0, and that closure stays pure and Apache-2.0 compatible."
    anchor: "3-2-the-gate-pin-and-the-closure"
  - id: "R-2"
    kind: requirement
    text: "The envelope depends on ed25519-dalek 3, and no curve25519-dalek below 5.1.0 is in the workspace's resolved graph; deny.toml carries no ignore for RUSTSEC-2026-0620."
    anchor: "3-1-the-signature-crate"
  - id: "R-3"
    kind: requirement
    text: "The shipped secret detector's identity is statecraft/secret-detector/v1:action-gate-core@0.3.1+registered."
    anchor: "3-3-the-detector-identity"
  - id: "R-4"
    kind: requirement
    text: "Admission decisions, refusal codes, their order, the serialized Admission, the policy-eval claim, signatures and the golden vectors are unchanged."
    anchor: "3-4-what-does-not-change"
---

# 075: The envelope moves to ed25519-dalek 3 and action-gate-core 0.3.1

## 1. Purpose

RUSTSEC-2026-0620 (curve25519-dalek, AVX-512 scalar multiplication) is fixed
only in `>=5.1.0`; there is no fixed 4.x release. This workspace resolved two
copies: 5.x through `attest-ledger-core`, and 4.1.3 through
`statecraft-envelope`'s `ed25519-dalek` 2.2.0. A lockfile update cannot clear
the second, so `deny.toml` has carried a dated ignore as a bridge. The fix is
`ed25519-dalek` 3.0.0, which uses `curve25519-dalek` 5.1.0.

That move has one consequence outside the signature code. Spec 037 section
3.4 states that `action-gate-core` 0.3.0 adds three crates to the envelope's
normal closure, because its `sha2` 0.10.9 was already there through
`ed25519-dalek` 2.2.0. Version 3 does not bring `sha2` 0.10. Measured on
2026-11-30 with only the signature crate moved, six more crates (`sha2`
0.10.9, `digest`, `block-buffer`, `crypto-common`, `generic-array`,
`cpufeatures`) became attributable to `action-gate-core` alone, and
`admission_dependency_is_exact_pure_and_apache` failed.

`action-gate-core` 0.3.1 (action-gate, published 2026-12-01) is 0.3.0 with
`sha2` moved to 0.11, the release the envelope already depends on directly.
`git diff v0.3.0 v0.3.1 -- crates/action-gate-core/src` in action-gate is
empty: the decision rules and the default secret rules are the same source.

## 2. Territory

`crates/statecraft-envelope/` (spec 005's, extended): the manifest's two
dependency requirements, the closure test in `src/admission.rs`, and the
detector identity in `src/wire/screen.rs`. `Cargo.lock` follows. `deny.toml`
is claimed by no spec; this spec states when its ignore entry goes and does
not own the file.

## 3. Behavior

### 3.1 The signature crate

`statecraft-envelope` depends on `ed25519-dalek` 3. No source edit is needed:
the crate compiles and passes clippy unchanged. Ed25519 signatures are
deterministic and the algorithm is fixed by RFC 8032, so every signature and
verification result is the same; the golden vectors are the evidence. After
the move no `curve25519-dalek` below 5.1.0 is in the resolved graph, and the
`RUSTSEC-2026-0620` entry leaves `deny.toml` in the same change, so its
`ignore` list is empty.

### 3.2 The gate pin and the closure

This replaces the pin and the closure statement of 037 section 3.4, and 037's
requirement R-3.

`action-gate-core = { version = "=0.3.1", default-features = false }`: exact,
for the reason 037 gives, and without `checks-common`, so no `regex`. Three
crates enter the envelope's own normal dependency closure:
`action-gate-core` 0.3.1, `action-gate-types` 0.1.0 and
`canonical-keysort-json` 0.1.0. Each is Apache-2.0 and `unsafe_code =
"forbid"`, none has a build script, and none reads a clock, the environment,
the file system or the network. The core's other dependencies are already in
the envelope's closure without it: `serde`, `serde_json`, `hex` and `sha2`
0.11, all direct dependencies of the envelope.

The measurement stays where 037 put it: the unit test
`admission_dependency_is_exact_pure_and_apache`, inside `--lib admission`,
reads the resolved graph and asserts the exact requirement, the three crates
by name and version, and the purity of each. Its two literals that name
0.3.0 name 0.3.1. Nothing else in the test changes.

Where 037 sections 1, 3.1 and 3.5 say "action-gate 0.3.0" they describe the
closed evaluation mode that release introduced, which 0.3.1 carries
unchanged. They are read as written.

### 3.3 The detector identity

This replaces the identity in 014's resolved decision "the shipped secret
detector" (2026-10-17). That decision defines the identity as action-gate-core's
default secret rules "at the release this workspace pins". The workspace pins
0.3.1, so the identity is

`statecraft/secret-detector/v1:action-gate-core@0.3.1+registered`.

The rules are the same source as at 0.3.0 (section 1), so the detector finds
exactly what it found. A wire policy names its detector exactly (014): a
policy written against the 0.3.0 identity is refused with `detector-mismatch`
by a build at this spec, and is rewritten to name the new identity. No
policy outside this repository's tests names the identity on the day this is
filed (searched on 2026-12-01: the platform, Rahi, wire-witness).

### 3.4 What does not change

For every policy and input: the admission decision, the refusal codes and
their order, the serialized `Admission`, the policy-eval claim, every
signature and every golden vector. 037's differential test against the
frozen evaluator and the existing suites hold this, unchanged.

## 4. Out of scope

- The `sha2` 0.10.9 other workspace crates still resolve through their own
  dependencies. It is no longer in the envelope's closure.
- Moving the platform's pin of the envelope, which is the platform's change.
- A rule for later moves of the gate pin. Each exact pin is adopted by
  review (037 section 3.4), so each move is its own amending spec.

## 5. Resolved decisions

**2026-12-01: one spec for both moves.** The gate pin moves only because the
signature crate does, and neither is green without the other: the signature
move alone fails 037's closure test, and the advisory stays open without it.

**2026-12-01: the detector identity follows the pin.** The alternative is to
keep the 0.3.0 identity because the rules did not change, and to redefine the
identity as the release the rules last changed in. That needs someone to
establish, at every later pin move, that the rules are unchanged, and a
mistake there is silent. An identity that names the linked release is true
by construction; its cost is that a policy is rewritten at each pin move.

**2026-12-01: 037 keeps its verification.** Its commands still test what
this spec requires of the gate, so this spec adds acceptance and replaces
none.

**2026-12-01: ratification.** This pull request flips the spec from
`draft` to `approved`. The flip takes effect only through the owner's
approval of the `review-exception` environment on this pull request's run,
which the gate enforces and which is the ratification of record.
This entry records that mechanism; it is not itself evidence of the
approval.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-envelope --locked --lib admission
cargo test -p statecraft-envelope --locked --test admission_differential
cargo test -p statecraft-envelope --locked --test vectors
cargo test -p statecraft-envelope --locked --test wire_exchange_admission
grep -q 'action-gate-core@0.3.1+registered' crates/statecraft-envelope/src/wire/screen.rs
sh -c '! grep -q "RUSTSEC-2026-0620" deny.toml'
sh -c '! cargo tree --locked -i curve25519-dalek@4.1.3 >/dev/null 2>&1'
```
