---
id: "123-run-record-submission"
title: "An operator submits a repository's run-record records and a chain segment to the platform cell, as exact line bytes, against the revisions they name"
status: approved
implementation: in-progress
created: "2026-12-05"
summary: >
  Amends spec 038 with the CLI half that platform draft 012 (evidence record
  kinds) names as missing. `hosted submit-records` reads the repository's
  run record from the product home, selects records by a fixed allowlist of
  subjects, withholds any record that holds session text, a known secret
  value or a local path, registers each revision the records name, and
  submits each record as one `statecraft-cli/run-record` artifact of its
  exact line bytes, plus one `statecraft-cli/run-record-segment` artifact
  naming the chain range, through the platform's existing intake. It is
  idempotent and resumes after a partial failure from a local submission
  ledger in the product home. The local chain stays authoritative; nothing
  is appended to it, and nothing submits except the operator's explicit
  invocation.
amends:
  - "038-hosted-client"
depends_on:
  - "003-work-and-run-semantics"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "007-family-envelope"
  - "038-hosted-client"
  - "042-per-run-provider-configuration"
  - "046-secret-type"
  - "053-operator-input-record"
  - "080-work-order-and-questions"
  - "082-judges-and-decision"
extends:
  # The verb beside spec 038's `hosted` group, and the selection, the
  # withholding and the encoding of what it sends.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # A submission whose `4xx` is answered with the digest of the cell's
  # answer, so that section 3.6 rule 6 can record it.
  - { spec: "038-hosted-client", unit: { kind: directory, path: "crates/statecraft-hosted/" }, nature: additive }
  # The exclusive lock on a named file that section 3.6 rule 7 holds on the
  # submission ledger.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "hosted submit-records sends only on the operator's explicit invocation; no other verb, no loop step and no host-mode worker invokes it, and --plan prints every request it would make and sends nothing."
    anchor: "3-1-the-verb"
  - id: "R-2"
    kind: requirement
    text: "The verb reads the registered repository's chain through spec 003's chain reader, refuses a chain that is filed elsewhere or does not verify, never reads a torn tail, and appends nothing to the chain."
    anchor: "3-2-what-is-read"
  - id: "R-3"
    kind: requirement
    text: "A record is a candidate for submission only when its subject is in section 3.3's allowlist; every other record is withheld, and the allowlist is a closed table in the binary that no option widens."
    anchor: "3-3-the-allowlist"
  - id: "R-4"
    kind: requirement
    text: "A candidate record whose line bytes contain a known secret value or a known local path prefix outside the allowance of section 3.4 is withheld whole and never altered; the reason is reported locally and never sent."
    anchor: "3-4-what-is-never-sent"
  - id: "R-5"
    kind: requirement
    text: "Each submitted record is one artifact of evidence type statecraft-cli/run-record whose bytes are the chain line without its newline, declared with section 3.5's reference, and submitted against the candidate's revision when its subject is a candidate subject and it names a candidate, and against its attempt's base revision otherwise."
    anchor: "3-5-the-submission-profile"
  - id: "R-6"
    kind: requirement
    text: "Every revision is registered before any artifact is submitted against it, and the segment artifact is sent only in the last submission of an invocation, after every earlier submission of that invocation was accepted."
    anchor: "3-6-order-idempotence-and-resume"
  - id: "R-7"
    kind: requirement
    text: "A repeat of an invocation over an unchanged chain sends no record the local ledger already records as accepted by that cell, and a submission that failed by transport or 5xx is retried with the same idempotency key and body; a 4xx stops the invocation."
    anchor: "3-6-order-idempotence-and-resume"
  - id: "R-8"
    kind: requirement
    text: "Each accepted submission is recorded, one JSON line, in the product home's submission ledger for the repository, naming the cell, repository id, revision id, idempotency key, response digest and the record hashes it carried; nothing is recorded in the repository, and no token reaches the ledger or any output."
    anchor: "3-7-the-local-receipt-of-submission"
  - id: "R-9"
    kind: requirement
    text: "Only once cli draft 127 is ratified and implemented, each submitted record's matching host.run-record signature line is submitted beside it as a statecraft-cli/host-signature artifact against the same revision, and the segment is signed under host.run-record-segment when a host key is usable; a missing or unusable signature never withholds a record or fails the invocation."
    anchor: "3-5-the-submission-profile"
  - id: "I-1"
    kind: invariant
    text: "No cell answer, and no failure to submit, changes the local chain, any fold over it, or any local verb's answer; a repository that never submits loses nothing."
    anchor: "3-8-the-local-chain-stays-authoritative"
  - id: "V-1"
    kind: verification
    text: "Against a loopback test cell: a fixture chain submits its allowlisted records as exact bytes against base and candidate revisions registered first, with a segment marking each withheld hash; with --include-repository-paths the attempt's prepare-workspace intent carrying detail.contract is submitted, and without it that intent is withheld local-path; operator-input, question and a record holding a secret value or the product home path are withheld; a repeat sends nothing new; a 5xx mid-invocation resumes with the same key; a 4xx stops before the segment; the chain file is byte-identical afterwards; no output holds a token."
    anchor: "verification"
    inputs:
      - "crates/statecraft-cli/src/hosted.rs"
      - "crates/statecraft-run/src/record.rs"
---

# 123: Run-record submission

## 1. Purpose

Platform draft 012 (evidence record kinds, sections 3.1 to 3.3 and 7) makes
the cell's Evidence ledger a projection of what its repository scopes hold,
and says host run records reach the cell only by submission through platform
spec 003 B-21's intake, one foreign artifact per record, exact bytes. Its
section 7 names the missing half: "A verb that submits run records and the
segment (B-3, B-4): statecraft-cli, a new spec amending 038". This is that
spec.

Spec 038 gives this product one act of evidence submission, `hosted submit
--receipt`, against one operator-named cell. The founding record's entry of
2026-10-12 lifted `F-01` for "device-grant login, evidence submission and
decision retrieval"; submitting run records is evidence submission to the
same cell under the same credential, so this spec reads it as inside that
lift, which the owner confirmed (section 5, 2026-12-09).

Constitution XIII holds unchanged: the run record is complete on the host
without a cell, submission is an operator's act and never a precondition, and
no local guarantee is deferred to the cell. Owner direction 2026-11-18/19
keeps execution local on hosts and folds the hub into the cell; this spec
moves records, not authority.

## 2. Territory

None claimed. The implementation adds the verb to `crates/statecraft-cli/`
(spec 006) beside spec 038's `hosted` group, reuses
`crates/statecraft-hosted/` (spec 038) for every request, reads the chain
through `crates/statecraft-run/` (spec 003), and builds references with
`crates/statecraft-envelope/` (spec 005). The implementing pull request
declares those `extends` edges; a draft that carried them would make the
gate refuse every change to those crates until ratification (precedent spec
102 section 2).

## 3. Behavior

### 3.1 The verb

```
hosted submit-records <path> [--run <run-id>] [--cell <origin>] [--plan]
                             [--include-repository-paths] [--withhold-operator-text]
```

1. `<path>` resolves to one registered repository as every run verb does
   (spec 002); the cell, repository id, client id and scopes come from the
   project's `.statecraft/hosted.json` exactly as spec 038 section 3.1 and
   O-1 require, and `--cell` overrides the origin only.
2. Without `--run`, every record of the chain the ledger (section 3.7) does
   not already record as accepted by this cell is considered; with it, only
   records whose `run_id` is that run.
3. `--plan` makes no network request. It prints the revisions it would
   register, each record it would submit (hash, subject, run, attempt,
   revision, digest, length), each record it would withhold (hash and local
   reason), the segment, the count of records carrying operator-typed text,
   and the residual of section 3.4. The plan is a pure function of the
   chain, the ledger, the declaration and the known-value set.
4. Only the operator's explicit invocation sends (spec 038 section 3.5
   rule 2). No other verb calls it; spec 083's loop driver has no step for
   it; spec 121's host-mode worker (draft) does not run it; acceptance,
   review and delivery never submit. The owner keeps it so for now (section
   5, 2026-12-09).

### 3.2 What is read

1. The chain is opened through spec 003's reader (`Chain::open`,
   `crates/statecraft-run/src/record.rs` at `555382e9b`), which refuses a
   chain filed under another spelling of the path and one whose links do not
   verify. Either refusal is exit 2 and nothing is sent.
2. The bytes submitted are the file's lines, read from
   `<home>/records/<key>.jsonl` (`chain_path`), each without its
   terminating newline, as stored. A line is used only when its parsed
   `LedgerRecord` equals the record the reader verified at the same
   position. A trailing incomplete line is a torn tail, never a record, and
   is never read for submission.
3. A record line today is the `attest-ledger-core` 0.2.0 `LedgerRecord`
   serialized compactly: `id`, `timestamp`, `previous_record_hash`,
   `record_hash` (`sha256:<hex>` over the canonical key-sorted JSON of the
   record without `record_hash`) and `payload`, spec 003's `Entry` (`kind`,
   `run_id`, `attempt`, `subject`, optional `idempotency_key`, `detail`,
   optional `effectId`). The first record's `previous_record_hash` is
   `statecraft:<key>`, where `<key>` is the digest of the registered
   repository's absolute root (`repository::key`): a digest, not a path.
4. The chain is append-only and is read as a snapshot of its complete lines;
   records appended during an invocation wait for the next one.

### 3.3 The allowlist

A record is a candidate for submission only when its `subject` is in this
table. The table matches platform draft 012 section 3.3's record kinds; the
binary holds it closed and no option widens it.

| Subject | Kinds | Canvas kind (platform draft 012) | Operator-typed text |
|---|---|---|---|
| `prepare-workspace` | intent, outcome, reconciliation | work order, run | none |
| `attempt` | outcome, reconciliation | run | none |
| `acceptance` | evidence | acceptance | none |
| `review-verdict` | evidence | judge verdict | none |
| `review-decision` | evidence | decision | `reason` when `by` is an operator |
| `delivery`, `delivery-result` | evidence | delivery | none |
| `question-answer` | evidence | question answer | `reason`, `note` |

**The attempt's intent is admitted.** An attempt's intent is the record of
kind `intent` and subject `prepare-workspace` (spec 003; `session.rs`
`INTENT_SUBJECT`); no record of subject `attempt` has kind `intent`, because
`attempt` is the outcome's subject. That intent carries `detail.contract`
(spec 003 section 3.1.3 rule 2), whose `request.specs` is platform draft 012
B-10's `run` link, and `detail.workOrder` (spec 080). It is on the allowlist
above and, like every candidate, stays under section 3.4's path check.

Withheld by subject, with the reason:

| Subject | Why |
|---|---|
| `question` | holds the held call's content, which is session text (spec 080 section 3.4) |
| `operator-input`, `operator-input-state` | holds the operator's steering text or command (spec 053) |
| `judge-session` | a judge's session bracket; its inputs are not the cell's to hold |
| every other subject (`loop`, `loop-step`, `halt`, `resume`, `stop-confirmed`, `control-grant`, `control-revoke`, `operation*`, `documentation-*`, `context-delivery`, `witness-sidecar`, `wire-evidence-*`, `refusals`, `workspace-preparation`, `fixed-export-*`, `question-state`, `question-defect`, a `provider-stream` evidence record) | not in platform draft 012's table; it would be kind `other` at best, and widening is a change to this spec |

`--withhold-operator-text` also withholds every `review-decision` whose
decider is an operator and every `question-answer`. Without it they are
submitted whole, as platform draft 012 open item 1 recommends while platform
spec 004 B-14 limits the pilot to the operator's own tenants; the owner
decided that item so (section 5, 2026-12-09).

### 3.4 What is never sent

The bytes of a record are submitted exactly or not at all: platform spec 003
B-13 keeps exact bytes and platform draft 012 B-3 declares a digest over
them, so nothing is redacted. A candidate record is withheld whole when its
line contains:

1. **A known secret value**, collected as spec 102 section 3.5 rule 1 (draft)
   collects them: the provider token of spec 042's store, every secret in
   spec 046's store, and this cell's held credential (spec 038 section 3.3),
   each value of 8 bytes or more. Local reason `secret-value`.
2. **A known local path prefix**: the product home, the user's home
   directory, the system temporary directory and the registered repository's
   root, each in its given and canonical spelling. Local reason
   `local-path`. With `--include-repository-paths`, an occurrence that begins
   with the registered repository's root (its workspaces under
   `.statecraft/state/` included) is allowed; every other prefix still
   withholds.

On 2026-12-05 every `prepare-workspace` intent carries the workspace's
absolute path as its `idempotency_key` (`session.rs`), and every `attempt`
outcome carries `workspaceRetained`, an absolute path. Without
`--include-repository-paths` those records are therefore withheld, and the
cell shows neither the work order nor the run kind nor platform draft 012's
`run` link. That is stated in the plan. The lasting fix is the owner's
decision of 2026-12-06 (section 5): an amendment of spec 003 makes new
records write the workspace path relative to the repository root, after
which a new intent and attempt outcome pass rule 2 without the option and
are submitted whole by default; a record written before that amendment
lands keeps needing `--include-repository-paths`. A run-record fixture
that platform draft 012 V-1 and V-3 read is therefore produced with `--include-repository-paths`, whose
allowance covers the default workspace under the repository root; this
draft's V-1 does the same.

Never sent, by construction: the retained provider stream and every other
launch record (spec 102 section 3.2, draft; spec 015), prompts, workspace
files, the product home's paths, environment values, any credential, the
local reason a record was withheld, and the submission ledger. The residual
is stated on every invocation, as spec 102 states its own: a secret the
product was not told about, and a path under no known prefix, are not
detected. The work order's `host` member (spec 080) is the host's name and
is sent when its record is; the plan names it.

### 3.5 The submission profile

Each submitted record is one artifact, declared with spec 005's `Reference`
as platform spec 003 B-14 extends it:

| Member | Value |
|---|---|
| `evidence_type` | `statecraft-cli/run-record` |
| `schema_version` | `"1"`: this spec's line format (section 3.2 item 3); see section 5 |
| `construction`, `digest`, `bytes` | `file-bytes-sha256` over the line bytes, their length |
| `producer_digest` | `{ construction: { "canonical-record-sha256": { canonicalization_version: "attest-ledger-link/0.2.0" } }, value }`, `value` the record's `record_hash` without its `sha256:` prefix |
| `subject` | the Git subject of the revision submitted against: the `origin` remote with userinfo removed, the commit and its tree, each with the repository's object format |

The revision a record is submitted against, as platform draft 012 B-3 says:

1. **Candidate subjects** are `acceptance`, `review-verdict`,
   `review-decision`, `delivery` and `delivery-result`. Such a record that
   names a candidate commit (an acceptance's `candidate`, a verdict's or
   decision's `candidate`, a delivery's `candidate`, a delivery result's
   delivery's `candidate`) is submitted against that candidate's revision,
   registered with the attempt's base as `base`.
2. **Every other record**, and a candidate-subject record that names no
   candidate, is submitted against its attempt's base revision: the
   `baseCommit` of the run and attempt's `prepare-workspace` intent,
   registered with no `base`.
3. A record whose revision cannot be named (no intent with `baseCommit`), or
   whose commit is not an object in the repository, is not submitted in this
   invocation; it is reported with local reason `no-revision` and marked
   withheld in the segment.

The segment is one artifact of evidence type
`statecraft-cli/run-record-segment`, `schema_version` `"1"`,
`file-bytes-sha256`, whose bytes are canonical JSON (sorted keys, no
insignificant whitespace, no trailing newline):

```
{ "chain": <record_hash of the chain's first record>,
  "records": [ { "hash": <record_hash>, "mark": "submitted" | "withheld" }, ... ],
  "segmentVersion": 1 }
```

`records` lists every record of the chain, in chain order, from the first
record this invocation submits to the last it submits. A record is
`submitted` when this invocation or an earlier one recorded in the ledger
had it accepted by this cell, and `withheld` otherwise; the local reason is
never written. The segment is a producer claim (platform draft 012 B-4).

**Host signatures, once cli draft 127 lands.** Until cli draft 127 (host
signing key) is ratified and implemented, `F-03` holds and nothing below
applies: every record and segment is submitted unsigned. From then on:

1. For each record submitted, the verb reads the chain's signature file
   (`<home>/record-signatures/<key>.jsonl`, draft 127 section 3.4) and, when
   it holds a well-formed `host.run-record` line whose `record_hash` is the
   record's and whose `payload_digest` is SHA-256 over the record's line
   bytes, submits that line, without its LF, as one artifact of evidence
   type `statecraft-cli/host-signature` (draft 127 section 3.4 rule 4's
   profile) in the same submission and against the same revision as the
   record. Several matching lines are each submitted.
2. The verb signs the segment's exact bytes under `host.run-record-segment`
   (draft 127 section 3.3) when a current host key is usable, and submits
   that signature line beside the segment, in the last submission.
3. Signatures are optional. A record or segment without one is submitted
   unsigned; a missing, malformed or non-matching line, or an unusable key,
   never withholds a record and never fails the invocation. The plan names
   which records carry a signature. A signature line holds no path and no
   secret (draft 127 section 3.4 rule 2's members), so section 3.4's check
   does not apply to it.
4. The cell joins each signature to its record by `payload_digest` and
   verifies it with draft 127's verifier (platform draft 012 B-9); the verb
   asserts nothing about trust.

### 3.6 Order, idempotence and resume

1. **Groups.** Candidate records are grouped by the revision they are
   submitted against. Groups are ordered by the chain position of their
   first record.
2. **Register first.** Every group's revision is registered with `POST
   /api/repositories/{id}/revisions` (platform spec 005 B-1) before any
   artifact is submitted, exactly as spec 038 section 3.5 rule 3 does; an
   existing revision is success and is recorded as `existing`.
3. **Submit.** Each group is one `POST /api/evidence/submissions` (platform
   spec 003 B-21) carrying its records' bytes in chain order and a manifest
   in spec 038's form. The last group also carries the segment, and it is
   sent only after every earlier group of the invocation was accepted, so a
   segment the cell holds never marks `submitted` a record the cell refused.
4. **Idempotence.** The `Idempotency-Key` is spec 038 section 5's
   construction over the repository id, the `RevisionId` and the submission
   bytes. The same records against the same revision are one artifact
   attestation at the cell whatever the key (platform spec 003 B-22).
5. **Resume.** A transport failure or `5xx` stops the invocation with exit 4,
   names the group, and records nothing for it. The next invocation
   recomputes the groups from the chain and the ledger; when the failed
   group is unchanged it is sent with the same key and body, and the cell
   returns the first outcome if the earlier request had arrived. A group that
   grew is a new body under a new key, and its earlier records still
   resolve to one attestation each.
6. **Refusal.** A `4xx` from the cell (spec 038 section 3.4) stops the
   invocation with exit 2, sends no later group and no segment, and is
   recorded in the ledger as refused with the response digest. Repeating it
   returns the same refusal (platform spec 003 B-22).
7. **One at a time.** An invocation holds an exclusive lock on the
   repository's ledger; a second concurrent invocation refuses
   `submission-in-progress` (exit 2) before reading the chain.

### 3.7 The local receipt of submission

Each submission outcome, accepted or refused, is appended as one JSON line to
`<home>/hosted/run-records/<key>.jsonl`, where `<key>` is the chain's own
key: `cell`, `repository`, `revision`, `registered` (`new` or `existing`),
`idempotencyKey`, `responseDigest`, `outcome` (`accepted` or `refused`),
`records` (the record hashes carried), `segment` (its digest, when carried)
and `attestations` (the ids the cell returned). The file is the product
home's, not the repository's: the run record lives in the product home so
that a supervised process cannot reach it (`record.rs` module comment), and
a ledger that decides what is sent next must not be reachable either. Spec
038's `.statecraft/state/hosted/submissions.jsonl` is unchanged and keeps
recording `hosted submit --receipt`.

The ledger is a record of what was sent and answered. It is never the
authority for the chain and never for the cell's state; a ledger lost or
deleted causes a resend, which platform spec 003 B-22 makes harmless. The
answer of the verb (spec 007 envelope) carries the same members per group
and the counts withheld by local reason, and exit 0 means every group was
accepted; it says nothing about admission, which `hosted decision` reports.

### 3.8 The local chain stays authoritative

No cell answer, and no failure to submit, changes the local chain, any fold
over it, or any local verb's answer (constitution XIII; platform draft 012
B-2). The verb appends no record: a record of a submission in the chain would
itself become a candidate for the next submission and would make the chain's
content depend on a service. A repository that never submits loses nothing.

### 3.9 Observable negative cases

| Case | Required result |
|---|---|
| No declaration, no credential, or `401` | Spec 038 section 3.4: exit 2, "log in to <origin>"; nothing sent |
| Chain filed elsewhere, or links do not verify | Exit 2; nothing sent |
| `--run` names no run in the chain | Exit 2 (usage of a value), nothing sent |
| Nothing new to submit | Exit 0, "nothing to submit"; no request |
| No `origin` remote | Exit 2: the Git subject cannot be named; nothing sent |
| A record holds a secret value or the product home path | Withheld whole; marked `withheld` in the segment |
| An operator-input or question record | Withheld by subject |
| A candidate commit missing from the repository | That record `no-revision`, withheld; others proceed; exit 1 |
| `5xx` on the second of three groups | Exit 4; first group recorded; no segment sent; rerun resumes with the same key |
| `4xx` on a group | Exit 2; refusal recorded; no later group, no segment |
| Same invocation twice on an unchanged chain | Second sends nothing; exit 0 |
| Two invocations at once | The second refuses `submission-in-progress` |
| Any output, ledger line or segment | Contains no token bytes and no withheld reason at the cell |

## 4. Out of scope

- Signing records, and the host key itself. Until cli draft 127 lands,
  `F-03` holds: every submitted record is unsigned, and platform draft 012
  B-9 reports it `host-key`, `unsigned`. Afterwards this verb only submits
  the signature lines draft 127 writes and signs the segment it writes
  (section 3.5); the key, its custody, the signature format and enrolment
  are draft 127's.
- Changing the run record's format, including making workspace paths
  relative (section 6, item 4).
- Reading anything back from the cell beyond the intake's and registration's
  answers; the cell's ledger routes are platform draft 012 B-13's.
- Erasure of submitted records (platform spec 004 B-15).
- Receipts: `hosted submit --receipt` is unchanged.
- Submission by a host-mode worker or the hub (spec 121, draft; platform
  draft 008), and more than one cell.

## 5. Resolved decisions

**2026-12-05: a new verb, not a flag on `hosted submit`.** `hosted submit`
is defined by its `--receipt` precondition and submits one artifact against
one revision; this verb submits many records across many revisions with a
segment. Sharing a name would blur two preconditions.

**2026-12-05: `schema_version` is `"1"`.** Platform draft 012 B-3 says "the
envelope's own version field, verbatim", but the `attest-ledger-core` 0.2.0
record carries no version field, and spec 003's `Entry` carries none either.
`"1"` names this spec's line format, as spec 038 writes `"1"` for the
receipt. Resolved in platform draft 012: its B-3 (section 3.2) now reads
`schema_version` `"1"` for this reason and cites this draft.

**2026-12-05: `producer_digest` is the record hash, and citations use a
different digest.** The record hash is the chain's link identity, which the
segment needs. But a run-record citation (a verdict's or decision's
`acceptance`) names the "record digest": SHA-256 over the payload as
serde_json writes it (`review.rs`, `digest`), not the record hash, so a
resolution by `producer_digest` would not match. Resolved in platform draft
012: its B-12 (section 3.6) now resolves a run-record citation by the
payload digest, computed at intake from the exact line bytes the cell holds
and indexed beside `producer_digest`.

**2026-12-05: withhold, never redact.** Exact bytes are what platform spec
003 keeps and what the digest declares; a redacted line would be a different
record that no chain holds.

**2026-12-05: known values and known prefixes, not patterns.** As spec 102
decided for trajectories: exact detection with a stated residual, rather
than a guess presented as a guarantee.

**2026-12-05: the segment rides in the last submission.** Platform draft 012
B-4 says the host submits one segment "beside the records of one
submission". Records of one invocation span several revisions and therefore
several intake submissions; this spec reads "one submission" as one
invocation and sends the segment last, so it never vouches for a refused
record.

**2026-12-05: the ledger lives in the product home.** See section 3.7.

**2026-12-05: no territory, no `extends`.** As spec 102 section 2 records.

**2026-12-06 (owner's decision): relative workspace paths in new
records.** Former section 6 item 4, option (a). Stripping the path from a
line is not possible (the cell keeps and digests the exact bytes, and the
segment's chain finding needs the record as the chain holds it), and a
separate path-free artifact (option (b)) would add a link source to
platform draft 012 B-10. Instead spec 003 is to be amended so new
work-order and attempt records write the workspace path relative to the
repository root; the amendment is its own spec, and until it lands
`--include-repository-paths` stays the operator's per-invocation choice,
shown in the plan. Platform draft 012 B-10 is unchanged by it. Source:
the owner's answer of 2026-12-06 to the screen drafts' decision table
(decision 4, "relative workspace paths in new records", taken as
recommended), relayed by the orchestrating session; platform draft 012
section 5 records the same decision. Amending a draft's open item is an
agent's act under AGENTS.md "Approval semantics"; this entry ratifies
nothing, and the draft stays `draft`.

**2026-12-05: contradictions with ratified text.** Known contradiction (1),
signatures: untouched; records go unsigned under `F-03` until cli draft 127
lifts it for host keys, after which this verb carries host signatures
(section 3.5) and still signs no person's act, so platform spec 004 A-03 is
not engaged. (2), one live attempt and `F-10`: untouched; this
verb starts nothing. (3), approve and request-changes against land and hold:
decision records are submitted with the word they carry, and platform draft
012 B-7 shows it untranslated. (4), memory under `I-08`/`F-08`: untouched.

**2026-12-09 (owner's decision): run-record submission is inside `F-01`'s
lift.** Former section 6 item 1. The owner took the recommendation, recorded
with this spec's ratification as a dated entry beside the lift in the founding
record's section 5 and in spec 001 section 5: submitting run records is
evidence submission to the same operator-named cell. `F-02` is unaffected, for
the reason O-3 gave.

**2026-12-09 (owner's decision): submission is not automatic.** Former section
6 item 2. The owner took the recommendation: no verb, loop step or host-mode
worker submits before a host signing key exists (`F-03`) and platform draft
012's chain finding has run against a real chain. It is revisited then, as its
own amendment.

**2026-12-09 (owner's decision): operator-typed reasons are submitted during
the pilot.** Former section 6 item 3. The owner took the recommendation: they
are submitted while platform spec 004 B-14 limits the pilot to the operator's
own tenants, `--withhold-operator-text` is kept, and withholding becomes the
default before any other tenant is enrolled.

**2026-12-10: choices of the implementation.** The design was silent on
each; none changes a requirement. (1) Local reason words beside the three
the text names: `subject`, `operator-text`, and `line-changed` for a line
that is no longer the record the reader verified. (2) A prefix or secret is
searched for as its bytes and as its spelling inside a JSON string. Under
`--include-repository-paths` an occurrence is allowed when it lies inside
an occurrence of the repository root, so a root's other spelling does not
withhold it. (3) Known values are the provider token and every held hosted
credential's tokens, as spec 102's export collects them; spec 046 defines
a type and no store, so no further value exists to collect. (4) A commit
is used only when it is a lowercase hexadecimal object id; a candidate's
base must be an object too, and a record whose attempt has no intent
`baseCommit` is `no-revision` even when it names a candidate. (5) The
segment and a signature line are declared with their evidence type,
version, construction, digest and length only; `subject` and
`producer_digest` are the record's. (6) Userinfo is removed from an
scp-like remote (`user@host:path`) as from a URL. (7) `--plan` takes no
lock and writes nothing; the lock of section 3.6 rule 7 is on the ledger
file itself. The chain is read with `Chain::read`, the same reader, which
creates no directory. (8) Every `4xx` of the submission route is recorded
as refused, a `401` included; a refused registration records nothing,
because no submission was made. (9) Exit 1 whenever a considered record is
`no-revision` and nothing failed. (10) The ledger's accepted set is
matched on the cell's origin and the repository id.

## 6. Open for the owner

1. **Is run-record submission inside `F-01`'s 2026-10-12 lift?** Closed by the
   owner on 2026-12-09 (section 5): run-record submission is inside `F-01`'s
   2026-10-12 lift. Kept as a numbered entry so later references stay stable.
2. **Should submission ever be automatic?** Closed by the owner on
   2026-12-09 (section 5): submission is never automatic for now. Kept as a
   numbered entry so later references stay stable.
3. **Operator-typed reasons.** Closed by the owner on 2026-12-09 (section 5):
   operator-typed reasons are submitted during the pilot. Kept as a numbered
   entry so later references stay stable.
4. **Local paths in work-order and attempt records.** Closed by the owner
   on 2026-12-06 (section 5): option (a), an amendment of spec 003 writes
   the workspace path relative to the repository root in new records. Kept
   as a numbered entry so later references stay stable.
5. **Platform draft 012's `schema_version` and citation digest** (section 5).
   Closed 2026-12-05: platform draft 012 B-3 and B-12 now read as this spec
   asked; nothing remains for the owner.

## 7. Surfaces

Platform routes this verb calls, all existing:

| Route | Spec |
|---|---|
| `<origin>/.well-known/oauth-protected-resource`, the issuer's discovery document, its token endpoint (refresh) | spec 038 sections 3.1 to 3.3; Rahi 038 |
| `POST /api/repositories/{id}/revisions` | platform spec 005 B-1 (section 3.2's thin path) |
| `POST /api/evidence/submissions`, role `submitter` | platform spec 003 B-21, B-22 (section 3.6) |

Local surfaces it reads: spec 003's chain (`Chain::open`, `chain_path`),
spec 038's declaration and credential store, spec 042's and spec 046's
stores for known values.

Missing, and who should own each:

| Surface | Owner |
|---|---|
| A read of which run-record hashes a scope holds for one chain, so resume can use the cell's truth rather than the local ledger | platform draft 012 (a filter on its B-13 ledger route) |
| The cell's validator for `statecraft-cli/run-record` and the segment, and its chain finding | platform draft 012 B-3, B-4 |
| A serving intake on the deployed cell | platform spec 004 (`issuer-establish` has not run) |
| A device login that has ever run (`hosted login`), and browser sign-in to approve it | spec 038 (never run); Rahi (identity-provider CSP defect) |
| A host signature over each record, its signature file and verifier | cli draft 127, lifting `F-03`; this spec submits the lines (section 3.5) |
| Relative workspace paths in new records | statecraft-cli spec 003, by amendment (section 6, item 4) |

## Verification

Each line is one command. The first is the selection, the withholding and
the encoding; the second is V-1 and every row of section 3.9 through the
built binary; the last two are the recorded refusal and the ledger's lock.

```verify:cli
cargo test -p statecraft-cli --locked --lib record_submission
cargo test -p statecraft-cli --locked --test hosted_submit_records
cargo test -p statecraft-hosted --locked --test hosted a_recorded_submission
cargo test -p statecraft-run --locked --lib a_named_file_is_locked
```

V-1 is proved by a test in `crates/statecraft-cli/`
against a loopback test cell, as spec 038 section 5 admits plain `http` for
one, over a fixture chain written through spec 003's `Chain::append`. The
test also checks that the `payload` member's bytes in each fixture line hash
to the record digest `review.rs` computes, the property section 5 asks the
platform to rely on.
