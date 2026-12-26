---
id: "155-registration-refusal-words"
title: "The hosted client reads the platform's closed refusal word on a revision registration, passes it through with its class, and never invents one"
status: approved
implementation: in-progress
created: "2026-12-12"
summary: >
  Amends spec 038. The platform adopted P-32 (statecrafting/statecraft #157,
  squash c2e9da4), which amends its spec 005 B-1, and #158 (squash 2996c92)
  made its two registration routes answer a refusal as a status and one
  closed word: 422 for the caller's input, 404 not found, 503 for a state of
  the cell, 500 internal. Spec 038 section 3.4 classifies by status alone and
  never reads the body. This spec has the client recognise the closed list
  per status on the registration answer it reads, pass the word through with
  its class in the family envelope, and keep every other answer a plain
  refusal or failure with its status, never a guessed word. A cell
  before 2996c92 answers otherwise, so both answers are read.
amends:
  - "038-hosted-client"
depends_on:
  - "006-command-surface"
  - "007-family-envelope"
  - "038-hosted-client"
  - "123-run-record-submission"
extends:
  # The registration answer's status, word and class, in the client's error.
  - { spec: "038-hosted-client", unit: { kind: directory, path: "crates/statecraft-hosted/" }, nature: additive }
  # The same in the `hosted` verbs' answers.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
obligations:
  - id: "R-1"
    kind: requirement
    text: "A non-2xx answer to POST /api/repositories/{id}/revisions carries a reason only when its body is a JSON object whose error member is a string equal, byte for byte, to a word section 3.1 lists for that answer's status; the word is passed through unchanged, and no other answer carries a reason."
    anchor: "3-1-the-closed-list"
  - id: "R-2"
    kind: requirement
    text: "A recognised reason maps to its class and exit: caller-input exits 2 with error.kind refused; not-found exits 2 with error.kind refused; unavailable exits 4 with error.kind io; internal exits 4 with error.kind io; error.details carries status, reason and class, and detail only where section 3.2 admits it."
    anchor: "3-2-the-class-and-the-exit"
  - id: "R-3"
    kind: requirement
    text: "An answer with no recognised reason (an absent or non-JSON body, a word not listed, or a listed word under another status) is classified by spec 038 section 3.4 as today, error.details carries its status and neither reason nor class, and the body's text is never rendered."
    anchor: "3-3-an-answer-without-a-known-word"
  - id: "I-1"
    kind: invariant
    text: "On a request that presents no delegation (spec 154 R-10 reads one that does): no answer is retried; 401 and 403 are classified as spec 038 section 3.4 rule 2 says; the submission and decision routes are read as before; a refused or failed registration still ends hosted submit and hosted submit-records with nothing submitted and nothing recorded; no token byte reaches any output."
    anchor: "3-4-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "For each word of section 3.1 under its status, a fixture cell's answer yields that reason, class, exit and error.kind in the --json envelope; the free-text 503 answers of a cell before 2996c92, a listed word under another status, an unlisted word, an extractor's plain-text 422, an empty body, and a 403 or 404 carrying a word of platform 017 B-2, 019 B-5 or 020 B-1 and B-6 each yield the status-only refusal or failure with no reason and without the body's text; a detail over 512 bytes or with a control character is dropped and the reason kept."
    anchor: "verification"
    inputs:
      - "crates/statecraft-hosted/src/api.rs"
      - "crates/statecraft-hosted/src/lib.rs"
      - "crates/statecraft-cli/src/hosted.rs"
---

# 155: The hosted client reads the registration refusal words

## 1. Purpose

Spec 038 section 3.4 classifies a hosted answer by status alone: `2xx`
passes, `401` and `403` are named, any other `4xx` refuses (exit 2), and a
`5xx` failed (exit 4). The body of a refused registration is never parsed.
Until 2996c92 that was the only safe reading: the platform answered every
registration failure `503` with the underlying error's text, so a caller's
bad object format read as the cell's outage, and the text could carry an
object-store key, a scope name or two policy digests (platform register
`P-32`, "What the code does today").

`P-32`, adopted by the platform's owner on 2026-12-11 (#157, squash
c2e9da4), amends the platform's spec `005` B-1 with a closed vocabulary, and
#158 (squash 2996c92, 2026-12-12) implements it in `Unregistered`
(`crates/statecraft-platform/src/review.rs`). The platform's own 2026-12-11
entry in its `005` records that stating the vocabulary in this product's
hosted spec is this repository's to do. This spec does it.

## 2. Territory

This spec establishes no file. The implementing change edits
`crates/statecraft-hosted/` (spec 038's), carrying the status and reason
from `api::classify` to `Error`, and the hosted answer in
`crates/statecraft-cli/src/hosted.rs` (spec 006's binary, extended by 038),
adding tests in both crates and declaring its `extends` edges; a draft
declares none.

## 3. Behavior

### 3.1 The closed list

The platform's list at 2996c92, from its spec `005` B-1 as amended by `P-32`
and from `Unregistered::body` in `crates/statecraft-platform/src/review.rs`.
Every refused registration answers `{"error": <word>}`; the members marked
below also carry `detail`.

| Status | Words | Class | `detail` |
|---|---|---|---|
| `422` | `object-format-unsupported`, `origin-required`, `commit-required`, `registration-invalid` | `caller-input` | always: the registration constructor's message, describing the input |
| `404` | `not found` (with its space; the body a route answers for a repository the caller cannot name) | `not-found` | never |
| `503` | `no-cell`, `signing-unavailable`, `issuer-not-enrolled`, `issuer-refused`, `object-store-not-ready`, `object-store-unavailable`, `store-unavailable` | `unavailable` | on `issuer-refused` only: the shared crate's eligibility judgement |
| `500` | `internal` | `internal` | never |

1. The list is keyed by status. A word is recognised only under the status
   that lists it, compared byte for byte; the client never folds case,
   trims, or matches a prefix.
2. The list is `P-32`'s whole vocabulary for both registration routes
   (platform 005 B-1). `origin-required` is answered only by
   `POST /api/repositories`, which this client does not send (spec 038
   section 4); it is listed so the table stays `P-32`'s and is never partly
   copied. Other platform specs add words on the same route, answered
   `403` in the caller's tenant and `404` across tenants: section 3.5 says
   how they are read. A `404` carrying one of them is not the `not found`
   row, so it is a word the list does not hold under that status (section
   3.3).
3. The client reads it on `POST /api/repositories/{id}/revisions`, which
   both `hosted submit` (spec 038 section 3.5) and `hosted submit-records`
   (spec 123) send.

### 3.2 The class and the exit

| Class | Exit | `error.kind` | Reads as |
|---|---|---|---|
| `caller-input` | 2 refused | `refused` | the request is wrong; the same request fails the same way |
| `not-found` | 2 refused | `refused` | the repository id names nothing this caller can see |
| `unavailable` | 4 failed | `io` | the cell is not able to register now; the same request may succeed later, unchanged |
| `internal` | 4 failed | `io` | the cell failed; nothing about the request is known to be wrong |

1. `error.details` carries `status` (the integer), `reason` (the word) and
   `class`. It is an object today (`{}`), so these are added members, a
   compatible change under spec 007 section 3.1.
2. `detail` is carried only on a `422` word and on `issuer-refused`, only
   when it is a string of at most 512 bytes with no control character, and
   is rendered as data, never interpreted; any other `detail` is dropped and
   the reason kept (section 6 item 4). The
   `detail` of any other answer is ignored.
3. The human output names the route template, the status and the word, and
   the `detail` where carried. For `unavailable` it says the same request
   may succeed later; it names no verb (section 6 item 1).
4. `error.kind` stays within the family's ten (spec 007 section 3.2): no
   kind is added for `unavailable`. A cell `500` is `io`, not `internal`,
   which the family reserves for a defect in this product.

### 3.3 An answer without a known word

1. Absent body, a body that is not JSON or not an object, an `error` that is
   not a string, a word the list does not hold, and a listed word under
   another status all carry no reason. Each is classified by spec 038 section
   3.4 exactly as today, and `error.details` carries `status` only.
2. The body's text is never rendered for such an answer. The cell before
   2996c92 put internal text in it, and an unrecognised word is not known to
   be free of it.
3. **A cell before 2996c92.** The image the platform deployed on 2026-12-14
   (built from `ccc1a48`) contains it; a cell on an older image answers every failure `503` with free text such as `no cell`, `object store not
   ready`, `no issuer key; the cell cannot sign a registration`, a
   validation message or a storage error. None is a listed word, so each is
   a plain failure, exit 4, as today: on that cell a caller's bad input
   still exits 4. Its `404` from the door already answers `{"error": "not
   found"}` and is recognised. On a newer cell the same inputs answer
   `422` and exit 2, with no client change.
4. A `422` the platform's JSON extractor answers before the handler runs
   (a body that does not deserialize) carries plain text and so no reason:
   a plain refusal, exit 2. `P-32` leaves that answer unchanged.
5. The platform records one known limit at 2996c92 (its spec `002`): an
   ordering-row failure inside the scope writer is answered `500`
   `internal`, not `503` `store-unavailable`. The client reads what is
   answered; the exit is 4 either way.

### 3.4 What does not change

This section is about a request that presents no delegation. The answers to one
that does are read as spec 154 section 3.3 and R-10 say.

No verb retries any answer; there is no `Retry-After` to read (`P-32`
question 6). Spec 038 section 3.4 rule 2's `401` and `403` handling, section
3.6's decision `404` as "not registered", and the submission route's reading
(spec 123's recorded refusal included) are unchanged. A refused or failed
registration ends `hosted submit` and `hosted submit-records` with nothing
submitted and nothing recorded, as spec 123 section 3.6 rule 2 says. No
output carries a token, and none names a URL.

### 3.5 Words other platform specs add

The registration route answers more words than `P-32` lists:

| Platform spec | Words | Status |
|---|---|---|
| 017 B-2 (section 3.2's closed list; not every word arises on this route) | `delegation-scope`, `delegation-invalid`, `delegation-expired`, `delegation-revoked`, `host-request-invalid`, `host-request-malformed`, `host-request-replay-capacity`, `body-too-large`, `principal-kind-refused`, `kind-role-mismatch`, `delegation-not-admitted` | `403` in the caller's tenant, `404` across tenants |
| 019 B-5 | `delegation-scope`, for a delegated registration naming no `branch` or one outside the Execution block's `branchPrefix` | as 017 B-2 |
| 020 B-1 and B-6 | `principal-suspended`, `principal-revoked`, `session-predates-generation` | `403` in the owning tenant, `404` across tenants |

1. None joins section 3.1's table, and none carries a reason in the
   envelope: each is read as section 3.3 reads a word the list does not
   hold, so behaviour for every caller today is unchanged (R-3, I-1).
2. A request that presents a delegation is sent only by spec 154's
   delegated run, and spec 154 R-10 says how its words are read.
3. No such request is admitted until 017 B-3's block is lifted under
   platform 026; until then
   the cell answers `delegation-not-admitted`, read under rule 1.
4. Whether these words should join section 3.1's table is section 6
   item 6.

## 4. Out of scope

- `POST /api/repositories`, which spec 038 section 4 leaves to an admin.
- The vocabulary of any other route, including the platform's shared `door`
  arm, whose `503` `store-unavailable` now reaches every review and evidence
  route (section 6 item 3).
- Retrying, backing off, or waiting for an image roll.
- Editing the platform repository.

## 5. Resolved decisions

**2026-12-12 (drafting): the list is keyed by status and matched exactly.**
The platform states the words per status, and a word under another status
means the platform and this table disagree; reading it as the listed class
would guess. It stays a plain answer with its status.

**2026-12-12 (drafting): an unrecognised body is never rendered.** Spec 038
section 3.4 never parsed it, and the pre-2996c92 text is exactly what
`P-32` names as leaking internals. Passing only listed words through keeps
that property on both cells.

**2026-12-16: the table is `P-32`'s vocabulary, not the route's whole
list.** Platform 017 B-2 adds its closed delegation words on the route,
`403` in the caller's tenant and `404` across tenants, 019 B-5 adds
`delegation-scope` for a delegated registration's branch, and 020 B-1 and
B-6 add `principal-suspended`, `principal-revoked` and
`session-predates-generation`. Section 3.1 rule 2 and the `404` row no
longer claim the whole list, and section 3.5 reads the added words as
unlisted; how a delegated run reads them is spec 154's. Platform 020 is
cited at statecrafting/statecraft #184 head 5175beb.

**2026-12-12 (drafting): `unavailable` keeps exit 4.** The family exit
contract has no retryable code, and 038 already sends every `5xx` to 4. The
class, not the exit, says the same request may succeed later.

**2026-12-25 (owner's decision, "go with all your recommendations").** Items 1 to 6
of section 6 as recommended. The three issuer words name no verb, a `404` keeps
`refused`, the other routes wait for a later spec, `detail` is bounded at 512
bytes, the issuer's judgement is opaque, and the words of other platform specs
stay plain answers until the platform admits a delegation. Cost: until then a
suspended or revoked person's refusal carries no word.

**2026-12-25 (built): what the messages say.** All of section 3 is built. The
human output says that the cell's operator must act for `issuer-not-enrolled`,
`signing-unavailable` and `issuer-refused`, and also that the same request may
succeed later, as for every `unavailable` word. A `401` or `403` carries its
status in `error.details` too, since section 3.3 excepts neither.

## 6. Open for the owner

Nothing is open: items 1 to 6 are answered in section 5 and kept as written.

1. **Whether `issuer-not-enrolled`, `signing-unavailable` and
   `issuer-refused` name a next verb.** No verb of this product enrols a
   cell's issuer key; it is the cell operator's act on the platform.
   Recommendation: name none, and say the cell's operator must act.
   Consequence: the message points to a person, not a command; a later
   spec adds a verb to it if this product gains one.
2. **The `404`'s `error.kind`.** Recommendation: keep `refused`, as today,
   with `class` `not-found` in `error.details`. Consequence: no existing
   `error.kind` changes value; switching to the family's `not-found` kind
   would change one for every caller keyed on it.
3. **The `door` arm on the other routes.** Since 2996c92 the submission and
   decision routes can answer `503` `store-unavailable` too.
   Recommendation: leave them to a later spec once the platform states their
   vocabulary. Consequence: there it reads as a plain failure, exit 4, with
   no reason, as today.
4. **The `detail` bound.** Recommendation: pass a `detail` of at most 512
   bytes with no control character; drop any other, keeping the reason.
   Consequence: no unbounded cell text reaches the output; a longer
   validation message is lost and the word still says which check refused.
5. **`issuer-refused`'s judgement values.** The platform does not close them
   (they come from the shared crate: not yet effective, expired, rotated
   out, revoked). Recommendation: carry it as opaque data, never a decision
   input. Consequence: a new judgement needs no change here, and no caller
   may branch on it.
6. **The words other platform specs add (section 3.5).** Options: (a) list
   them in section 3.1's table under `403` and `404`, with a class each,
   so `error.details` carries them for every caller; (b) keep them plain
   answers. Recommendation: (b) until the platform admits a delegation (platform 026), then reopen with the delegated path's
   output. Consequence: a suspended or revoked person's registration reads
   as spec 038's `403` handling with no word, and nothing changes for
   today's callers.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-hosted --locked --test registration_refusal a_registration_refusal_
cargo test -p statecraft-cli --locked --test hosted_registration_refusal registration_refusal_
```
