---
id: "165-standard-export-formats"
title: "An attempt's evidence is exported as in-toto statements and SLSA provenance a buyer verifies with standard tools, a projection that is never read back"
status: draft
implementation: pending
created: "2026-12-18"
summary: >
  Amends specs 006 and 102. The run record is hash-chained and is the one
  authority on what an attempt built, how acceptance judged it, what the
  judges said and whether it landed, but only this product reads it. This
  spec adds a one-way projection of one attempt's committed records into
  in-toto Statement v1 documents: SLSA provenance v1 for the attempt as a
  build, and statecraft predicates for the acceptance, the judge verdicts and
  the decision, each with the candidate commit and tree as its subject. It
  states which claims map cleanly, which map with loss and which do not map,
  including the owner's SSH reserved-act signature, which is not a Sigstore
  signature. The export carries only identifiers, digests, counts, times and
  closed words, is never read back by any verb, decision or gate, and leaves
  the signing route, the predicate names and any transparency log to the
  owner.
amends:
  - "006-command-surface"
  - "102-accepted-runs-as-agent-trajectories"
depends_on:
  - "003-work-and-run-semantics"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "007-family-envelope"
  - "046-secret-type"
  - "057-release-delivery"
  - "082-judges-and-decision"
  - "097-records-as-opentelemetry-spans"
  - "099-hook-failure-classes"
  - "102-accepted-runs-as-agent-trajectories"
  - "119-signed-owner-exception"
  - "127-host-signing-key"
  - "141-owner-signers-required"
  - "150-host-request-and-commit-key"
  - "161-admission-policy-v2"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Each exported statement is computed from records already appended to the attempt's chain: its subjects, fields and record references are a pure function of those records, so exporting the same records twice yields the same bytes; the product never reads an exported statement, its signature or any answer about it back into a record, a verb, a decision or a gate."
    anchor: "3-1-the-projection"
  - id: "R-2"
    kind: requirement
    text: "Every statement is an in-toto Statement v1 whose subjects are the candidate's commit and tree as gitCommit and gitTree digests, and whose predicate names, by record_hash, each record it was projected from; a claim section 3.3 marks as not mapping is never emitted in any form."
    anchor: "3-2-the-statement"
  - id: "R-3"
    kind: requirement
    text: "A statement carries only the fields section 3.3 lists, each an identifier, a digest, a count, a record timestamp or a word from a closed set; no credential, token, key material, prompt, provider stream, error text, path outside the repository, operator name, reason text, finding summary, email or remote URL is exported."
    anchor: "3-5-what-the-export-never-carries"
  - id: "R-4"
    kind: requirement
    text: "No exported document calls a signature Sigstore-verifiable unless a Sigstore verifier accepts it; the owner's reserved-act signature and the host's record signatures are never re-encoded as, or described as, a DSSE or Sigstore signature."
    anchor: "3-4-signatures"
  - id: "I-1"
    kind: invariant
    text: "An export that is refused, fails or is interrupted never changes an exit code of another verb, an outcome, a record or a decision; it appends nothing to the run record and writes only the path the operator names."
    anchor: "3-6-where-it-is-written"
  - id: "V-1"
    kind: verification
    text: "From recorded fixture chains: an accepted attempt exports statements whose subjects equal the acceptance record's candidate commit and tree; exporting twice gives identical bytes; a fixture holding a known secret value, an operator name, a reason, a finding summary and an absolute path exports none of them; an unaccepted attempt is refused without the flag; an edited record is refused naming its record_hash; an existing output path is refused and left unchanged."
    anchor: "verification"
    inputs:
      - "crates/statecraft-cli/src/trajectory.rs"
      - "crates/statecraft-cli/src/trace.rs"
      - "crates/statecraft-run/src/record.rs"
      - "crates/statecraft-run/src/review.rs"
      - "crates/statecraft-envelope/src/sign.rs"
---

# 165: Standard export formats

## 1. Purpose

The run record (spec 003 section 3.3) is append-only and hash-linked: each
record carries `record_hash` over its canonical bytes and the
`previous_record_hash` of the one before it. It holds the candidate an
attempt built, the acceptance that judged it, the judges' verdicts and the
land or hold decision (spec 082 section 3.5), and a host may sign each
record's line bytes (spec 127). All of it is readable only through this
product. A buyer who wants to check a decision has to trust our reader.

Two standard forms already reach outside: each release archive carries a
keyless build-provenance attestation in a Sigstore bundle (spec 057 section
3.4), and spec 097 projects runs as OpenTelemetry spans that are never read
back. This spec adds the third: the evidence of one attempt as in-toto
statements, so a buyer checks what was decided with tools they already
trust, and the ledger stays the one source of truth.

## 2. Territory

This spec establishes no file. The implementing change adds an attestation
writer to `crates/statecraft-cli/` (spec 006's) beside `trajectory.rs`, reads
records through `crates/statecraft-run/` (spec 003's), and declares its
`extends` edges; a draft declares none. Where section 6 item 1 chooses a
signing key, the crate that holds it is that item's consequence.

## 3. Behavior

### 3.1 The projection

The export is computed from committed records only, never from in-memory
state, a live process, GitHub or the network. It is a projection, as spec
097's spans are: derived, lossy where section 3.3 says, and never read back.
No verb, decision, policy, judge or gate reads an exported statement, its
signature, a verifier's answer about it, or a transparency log entry. If the
export and the ledger ever disagree, the ledger is right and the export is a
defect.

Before projecting, the writer verifies the chain from the attempt's first
record to its last: each `record_hash` recomputed and each
`previous_record_hash` matching. A chain that does not verify is refused,
naming the first record that fails. Same records, same bytes: keys sorted,
no insignificant whitespace, one trailing newline, and no value taken from
the clock, the host or the environment at export time (spec 102 section 3.6's
rule).

The verb (section 6 item 2) is

```text
run export --attestation <path> <run-id> --attempt <n> --out <file> [--include-unaccepted]
```

with spec 102's exportability rule: an attempt whose acceptance record does
not read `accepted` is refused unless `--include-unaccepted` is given. The
`--json` answer is a family envelope (spec 007) naming the file, its sha256,
and each statement's `predicateType` and digest.

### 3.2 The statement

The output is a JSON Lines file, one in-toto Statement v1 per line, in a
fixed order: provenance, acceptance, each judge verdict in record order,
decision. Every statement has the same two subjects, as in-toto resource
descriptors: `candidate` with digest `gitCommit` (the candidate commit) and
`candidate-tree` with digest `gitTree` (its tree), both from the acceptance
record's candidate identity. Every predicate carries `records`: the
`record_hash` of each record it was projected from, so a buyer holding the
ledger can find the source, and one holding only the export knows what it
was cut from.

### 3.3 The mapping

| Claim the ledger records | Source | Standard form | Mapping |
|---|---|---|---|
| The candidate commit and tree | acceptance record, candidate identity | Statement `subject`, `gitCommit` and `gitTree` digests | Maps cleanly. |
| The attempt as a build: spec, contract digest, base revision, work order digest, harness identity, run id, attempt, start and end | first intent, work order, attempt outcome | SLSA provenance v1: `buildDefinition.buildType` a statecraft URI, `externalParameters` the spec id, contract digest and work order digest, `resolvedDependencies` the base revision as `gitCommit` and the harness identity as a digest, `runDetails.metadata` the run id and attempt as `invocationId` and the record timestamps as `startedOn` and `finishedOn` | Maps with loss. SLSA's build levels assume a build platform that isolates the build and signs its own provenance. An attempt runs on an operator's host, the agent is not hermetic, and the statement is produced afterwards from records. The export therefore claims no SLSA build level, and `runDetails.builder.id` names the product and its version, not a trusted platform. The prompt and stream are not parameters it carries (section 3.5). |
| The acceptance verdict: word, base revision, policy digest, receipt digest, contract comparison | acceptance record (spec 082 section 3.5) | statecraft acceptance predicate | Maps with loss. No standard predicate states an independent acceptance against a written contract. The receipt's separately reported evidence dimensions (spec 005) are carried by digest and outcome word only. |
| Each judge verdict: check, slot, verdict word, `no-verdict` reason, independence facts, counted or superseded, finding ids and severities | verdict records | statecraft review-verdict predicate | Maps with loss. A finding's path and summary are free text and are not carried: a buyer learns that a check found something and how severe, not what. |
| The land or hold decision: value, `policy` with its digest or `operator`, verdict records considered, each finding `carried` or `waived` | decision record | statecraft decision predicate | Maps with loss. The operator's name and reason are not carried (personal data and free text); the predicate says `operator` and names the decision record. |
| The merge | delivery records, `land record` | a field of the decision predicate, not a subject | Maps with loss. The merge commit is GitHub's answer (spec 082 section 3.10), and a squash merge's tree need not equal the candidate's, so it is never a subject. |
| The chain's order and completeness | `previous_record_hash` | none | Does not map. A Statement is a standalone claim; in-toto has no hash-linked log. The `records` member names sources; it cannot show that nothing between them was left out. |
| The host's record signatures | spec 127 signature lines | none | Does not map. They sign `statecraft-envelope/v1`, a domain and the record's line bytes; DSSE signs its own pre-authentication encoding of a payload type and payload. A host signature cannot be moved into a DSSE envelope. |
| The owner's reserved-act signature | a pull request comment, verified by ci-gate (specs 119, 141) | none | Does not map. It is not in the ledger, so a projection of the ledger cannot carry it, and it is an SSHSIG over spec 119's four-line statement in namespace `statecraft-reserved-act`, often by a FIDO key, not a Fulcio certificate or a DSSE signature. Section 3.4 says how a buyer checks it. |
| The admission policy and the root set | AdmissionPolicy v2 (spec 161), RootSetV3 (spec 150) | a digest inside a predicate | Maps with loss. The digest is carried; the semantics (delegation, a strong human act, enrolled keys and their scopes) have no standard field, and a root set is not a Sigstore trust root. |
| The release build | release workflow, spec 057 section 3.4 | SLSA provenance in a Sigstore bundle, `.intoto.jsonl` beside each archive | Maps cleanly, and already exists. This spec changes nothing in it. |

Predicate type URIs and their schemas are section 6 item 3.

### 3.4 Signatures

The export writes unsigned Statements until section 6 item 1 is decided. An
unsigned Statement is evidence a buyer can recompute against a ledger they
hold, not evidence of who produced it.

A form Sigstore tooling verifies needs a DSSE envelope with payload type
`application/vnd.in-toto+json` around each Statement, signed either by a key
the buyer pins out of band, or keylessly by a short-lived certificate bound
to an OIDC identity. Either travels as a Sigstore bundle: the DSSE
envelope with its verification material, a public key hint for a pinned key
or the certificate for keyless, and a transparency log entry only where
section 6 item 4 allows one. Neither route exists for local evidence today. The host key
(spec 127) and the commit-signing key (spec 150) each sign under their own
domains only, and neither is reused for this.

The owner's reserved act stays an SSH signature. A buyer verifies it with
`ssh-keygen -Y verify`, the namespace `statecraft-reserved-act`, the four
lines spec 119 section 3.2 fixes, and the allowed signers the base's policy
pins; spec 141's user-present and user-verified flags are read from the
signature as that spec says. The export may name the pull request number and
head the decision's delivery records hold, so a buyer knows which statement
to check; it never carries the signature, which it does not have.

### 3.5 What the export never carries

The writer copies the fields section 3.3 names and has no "copy the detail"
path, as spec 097 section 3.5 has none. It never carries:

1. a credential, a provider token, a per-attempt token, a host-held
   credential, a header value or a URL with a query string;
2. private key material or a seed, of any key (spec 046's secret type
   refuses serialization, and the writer holds none);
3. a prompt, a provider stream, an event or message body, tool input or
   output, file content, a diff or a commit message;
4. error text: not even spec 099's redacted line (the error's first line,
   capped, with paths and token-like words replaced), only its closed class;
5. an absolute path, a path outside the repository, a workspace path, or a
   finding's path;
6. an operator's name, an email, a reason, a question or answer text, or
   any other free text a person or a session typed;
7. the repository's remote URL or owner and name (section 6 item 6);
8. a session metadata value (spec 097 section 3.7).

What remains is identifiers, digests, counts, record timestamps and words
from closed sets. As a second check, the writer applies spec 102 section
3.5's known-value pass to its own output before writing and refuses, naming
the secret, if any known value appears; it never writes a redacted export.

### 3.6 Where it is written

The export writes only the path `--out` names, with no-replace, refusing a
path that exists, a path inside the run's workspace or a missing parent
(spec 102 section 3.7's rule). It appends nothing to the run record and
contacts no network: no transparency log, no timestamp authority, no
GitHub. A refusal exits 2; a failed write exits 4 and leaves no partial
file.

## 4. Out of scope

- Changing the release workflow's attestation (spec 057).
- Signing local evidence with any key before section 6 item 1 is decided,
  and lifting founding deferral `F-03` for it.
- Publishing to a transparency log, a registry or the platform.
- Reading an export back, or importing another product's attestations.
- A SLSA verification summary or any claim of a SLSA build level.

## 5. Resolved decisions

**2026-12-18 (owner direction): standard formats at the edges.** The owner
directs an export, never a second source of truth, of the envelope's
evidence as in-toto attestations and SLSA provenance, and of signatures in a
form Sigstore tooling verifies, so a buyer checks a decision with tools they
already trust. The spec says which claims map cleanly, which do not, and
what the export must never carry.

## 6. Open for the owner

1. **The signing route for a Sigstore-verifiable form.** Options: (a) none:
   unsigned Statements, recomputed against the ledger; (b) DSSE signed by a
   dedicated export key, enrolled under the owner root as its own entry kind
   in a new root set version, whose public key the buyer pins; (c) keyless:
   a certificate bound to an OIDC identity, practical only in CI; (d) DSSE
   signed by the host key under a new domain. Recommendation: (b), with the
   key type chosen after measuring what the buyer's Sigstore tooling accepts
   for a pinned key. Consequence: a new key, a root set version and a
   domain; (c) would put the signer's identity, possibly an email, in the
   certificate; (d) breaks the one-purpose-per-key rule spec 150 kept.
2. **A verb of this CLI or a release-time artifact.** Options: (a) `run
   export --attestation`, local, the operator names the file; (b) a CI job
   that exports at release or merge time. Recommendation: (a). Consequence:
   the export needs the ledger, which lives on the operator's host; a CI
   export would need the ledger submitted first (spec 123), and release
   provenance already exists unchanged.
3. **Predicate types.** Options: (a) SLSA provenance v1 for the attempt and
   statecraft predicate URIs for acceptance, verdict and decision; (b) SLSA
   provenance only, folding the rest into its `externalParameters` and
   `byproducts`. Recommendation: (a), versioned URIs under a domain the
   owner names. Consequence: a buyer's policy engine needs our schemas for
   three predicates; (b) needs none but hides the decision inside build
   parameters, which reads as a claim SLSA does not make.
4. **A transparency log.** Options: (a) none; (b) Rekor for signed exports
   on request; (c) always. Recommendation: (a), revisited with item 1.
   Consequence: no public, permanent record of commit digests, run timing
   or a signer's identity; a buyer cannot check when an export was signed,
   only that the pinned key signed it.
5. **The buyer verification story.** Recommendation: one documented
   sequence: verify the release archive with GitHub's attestation verifier;
   verify each export Statement's signature (item 1) and match its subjects
   to `git rev-parse` of the commit they hold; verify the reserved act with
   `ssh-keygen -Y verify` against the base's allowed signers; and, with the
   ledger, recompute each `records` hash. Consequence: three tools, and the
   reserved act never through Sigstore; a document names exact commands
   only after the implementing change measures them.
6. **Naming the repository.** Options: (a) no repository identity in the
   export; (b) the `owner/name` spec 119's statement already names.
   Recommendation: (a) by default, (b) behind a flag. Consequence: a buyer
   ties the export to a repository by the commit digest alone; a private
   repository's name never leaves by default.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-cli --locked --test attestation_export attestation_export_
cargo test -p statecraft-cli --locked --test attestation_export never_carries_
```
