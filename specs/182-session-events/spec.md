---
id: "182-session-events"
title: "A person may have this product post plain session events, an attempt's outcome and a land or hold decision, to their own aicortex, off by default and never able to change a run"
status: approved
implementation: pending
created: "2026-12-22"
summary: >
  Amends specs 001, 002, 006 and 121. aicortex accepts session events from any
  producer. Where the person configures it, for the repositories they name,
  the supervisor posts one event when an attempt's outcome is recorded and
  one when a land or hold decision is. An event holds identifiers and closed
  words only. Nothing is sent by default, a failed send changes no outcome or
  exit code, and an event is never a receipt, an attestation or evidence. The
  person signs in on their own device, for writing only. The owner
  lifted founding deferral F-08 for this one-way sending only.
amends:
  - "001-boundaries-and-authority"
  - "002-environment-lifecycle"
  - "006-command-surface"
  - "121-host-mode-and-hub-login"
extends:
  # Section 2: the one request, its configuration and its credential file.
  - { spec: "038-hosted-client", unit: { kind: directory, path: "crates/statecraft-hosted/" }, nature: additive }
  # The sessionEvents member of home.json, and the one ignored elsewhere.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # Section 3.7's three verbs, the send after a verb, and host login's deletion.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "038-hosted-client"
  - "082-judges-and-decision"
  - "097-records-as-opentelemetry-spans"
  - "121-host-mode-and-hub-login"
  - "123-run-record-submission"
  - "168-provider-account-pool"
  - "178-account-label-stays-local"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Nothing is sent unless the person's home.json holds sessionEvents and lists the repository; no committed declaration, team policy, environment variable or run argument can turn it on or name a destination."
    anchor: "3-1-off-until-the-person-configures-it"
  - id: "R-2"
    kind: requirement
    text: "An event is built only from a record already on the chain, holds only the members section 3.3 lists, and is withheld when its bytes hold a known secret value or local path prefix."
    anchor: "3-3-what-an-event-holds"
  - id: "R-3"
    kind: requirement
    text: "An event's event_id is its source record's record_hash; an event the local log shows as answered or rejected is never sent again, any other recorded since the log began is sent again with the same bytes, and a missing or unreadable log begins again at now, so nothing recorded before it is ever sent."
    anchor: "3-6-retry-and-the-local-log"
  - id: "R-4"
    kind: requirement
    text: "The credential is the person's own device sign-in, asked for memory.write alone and refused when the token carries any other aicortex scope; it is kept in one owner-only file, and none is held on a machine that host login has bound."
    anchor: "3-7-the-credential-and-the-verbs"
  - id: "I-1"
    kind: invariant
    text: "No send, failure, timeout or answer changes an exit code, an outcome, a chain record, a stop word or a --json answer, and nothing in this product reads aicortex's answer to decide anything about a run."
    anchor: "3-5-a-failed-send-changes-nothing"
  - id: "I-2"
    kind: invariant
    text: "No text a session wrote, operator-typed text, person's name, local path, provider account label or reference, or value derived from a credential is sent; the bearer token goes only to the configured origin, in the Authorization header."
    anchor: "3-4-what-is-never-sent"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.8's table gives the result that row names, against a loopback stand-in for aicortex."
    anchor: "3-8-scenarios"
    inputs:
      - "crates/statecraft-run/src/record.rs"
      - "crates/statecraft-home/src/home.rs"
      - "crates/statecraft-hosted/src/credential.rs"
      - "crates/statecraft-cli/src/trace.rs"
---

# 182: Session events to aicortex

## 1. Purpose

aicortex's spec 033 accepts events from any session runtime at
`POST /api/v1/ingest/sessions` and turns each into a memory its owner can
recall. It has no producer yet. Spec 001 section 3.12 names this interface:
one-way, derived from the journal, with no credential, grant or live claim.

## 2. Territory

None claimed. The implementing change extends `crates/statecraft-home/`,
`crates/statecraft-environment/`, `crates/statecraft-hosted/`,
`crates/statecraft-cli/` and `crates/statecraft-host/`, and declares those
edges.

## 3. Behavior

**`F-08`.** The founding record deferred aicortex integration. The owner lifted
it for this spec's one-way sending only (section 5); the record's own entry
lands with this spec's ratification, and nothing is built before that. Reading
or recalling anything stays deferred.

### 3.1 Off until the person configures it

`home.json`, the operator's layer of spec 002, gains one optional member:

| `sessionEvents` member | Value |
|---|---|
| `origin` | aicortex's origin: `https`, no path, no userinfo. `http` for a literal loopback address only (spec 038). |
| `clientId` | The public native client id that aicortex declares; the proposed one is `statecraft-cli`. |
| `repositories` | A map from a registered repository's root to `{ "project" }`. |
| `project` | The name aicortex files the events under: 1 to 128 bytes of `[A-Za-z0-9._-]`. The person chooses it; it is never taken from a Git remote or a directory name. |

With no `sessionEvents`, or for a repository it does not list, nothing is
built, stored or sent. A project declaration that carries `sessionEvents`, or a
malformed member, turns sending off for that invocation with one line on
standard error naming it, and refuses no run: a repository must not choose
where its records go (spec 097 section 3.1).

### 3.2 Which events, and when

| Record appended to the chain (spec 003) | Event `kind` |
|---|---|
| `attempt`, the outcome | `outcome` |
| `review-decision`, `land` or `hold` (spec 082) | `decision` |

The verb that appended the record sends after its answer is written and before
it exits. Nothing is sent while an attempt runs. The supervisor sends: the
supervised session is never given the origin, the credential or a network
grant, and an invocation inside a run attempt sends nothing.

No start, end or usage event is sent: aicortex has no kind for one and refuses
unknown kinds. Nor is a reconciliation, which is an operator's finding, so an
attempt that left no outcome sends nothing.

### 3.3 What an event holds

One request carries one event with these members and no others:

| Member | Value |
|---|---|
| `producer.id`, `producer.version` | `statecraft-cli`, and this binary's version |
| `event_id` | the source record's `record_hash` |
| `session_id` | `<run id>/<attempt number>` |
| `project` | section 3.1's `project` |
| `spec` | the run's spec id |
| `kind` | section 3.2 |
| `actor` | `{ "kind": "human", "id": "operator" }` only for a decision an operator made; `{ "kind": "agent", "id": "statecraft-cli" }` for an outcome the supervisor observed or a decision the policy made |
| `timestamp` | the source record's time, in Unix seconds |
| `body` | one of the two sentences below |

- Outcome: `Attempt <n> of run <run> in <project> ended <outcome> at <time>,
  adapter <adapter>.` For `completed` it adds: `Completed means the attempt ran
  to its end, not that its work was accepted.`
- Decision: `Attempt <n> of run <run> in <project> was decided <land|hold> at
  <time> by <an operator|policy>.`

`<outcome>` is one of spec 003 section 3.4's five words. Each body names run,
attempt and time because aicortex merges events whose kind, scope and body are
equal. With no `scope` member, aicortex files the event under the token's
subject and `project`. A run is named after its spec, so two repositories can
hold the same run id; `project` and `event_id` tell them apart.

### 3.4 What is never sent

- A credential, or a hash, prefix, length or other value derived from one.
- A provider account's label, reference, type, headroom or ledger line (spec
  168 I-2 and section 3.6, spec 178 R-1).
- A prompt, a transcript, a tool call, its input or its output.
- A reason, note, question, answer or finding, and any operator's name.
- A local path, host name, Git remote, branch, commit, diff or file content.
- Token counts and cost.

An event whose bytes hold a known secret value or local path prefix (spec 123
section 3.4) is withheld and logged so. The spec id and project name are sent
and can say something about a private repository, so the person lists each one.

### 3.5 A failed send changes nothing

A verb sends at most 20 events, oldest first, within 5 seconds in total, and
stops at the first `not-sent` (section 3.6). A failure is one line on standard
error naming the origin's host, the count and the error class. The exit code,
outcome, chain, stop word and `--json` answer are what they would have been.

### 3.6 Retry and the local log

`<product home>/session-events/<repository key>.jsonl`, owner-only, opens with
the time it began and gets one line per attempted or withheld event: the event
as sent, the time and the result. It holds no token. It is not on the chain: a
chain record must not depend on a network answer (spec 097 section 3.8).

| aicortex answers | Result | Sent again |
|---|---|---|
| 200 with `admitted`, `merged`, `quarantined`, `duplicate` or `refused` | that word, with the memory id when given | never |
| 400 or 413 | `rejected`, with the problem's `code` | never |
| 401 after one token renewal, 403, 404 | `not-sent`; the line says to log in or check the configuration | by a later verb |
| 429, any 5xx, a timeout, no connection, a redirect, an unreadable answer | `not-sent` | by a later verb |

There is no background process: a later verb that appends to the same
repository's chain sends what is owed. aicortex answers `duplicate` for an
`event_id` it holds, so resending is safe while the memory exists. Erasing the
memory also removes that key, by aicortex's design, and a resend would bring
the content back. The log is what prevents it, so a log is never rebuilt:

1. When a verb on a listed repository starts and finds no log, or one it cannot
   read, it begins a new log at that moment and says so in one line on standard
   error. An unreadable log is set aside, not deleted.
2. A record older than its log's beginning is never sent. This holds for the
   first use too: the verb's own records are sent, and history is not.
3. What this loses: events still waiting when the log was lost never reach
   aicortex, and there is no way to send earlier history. The chain still holds
   every record.

### 3.7 The credential, and the verbs

The person signs in on their own device, for writing only. aicortex's spec 033
B-2 named a producer's own client credentials; its amendment D-6 allows a
person's device sign-in too (on its main branch since 2026-12-23, `eb548c4c`).
aicortex also has to declare and deploy a native client,
proposed as `statecraft-cli`, with the grants `device_code` and
`refresh_token` and the scope `memory.write` only. Until it does, `events
login` has nothing to sign in through: it exits 2 naming the client the issuer
refused, and events wait as `not-sent`. Tests use a loopback stand-in.

| Verb | Does |
|---|---|
| `events login` | The device grant of spec 038 sections 3.1 to 3.3 against `origin`, as `clientId`, asking for `memory.write` only. A token whose scope holds any other aicortex scope is not stored; the verb refuses, exit 2. |
| `events logout` | Revokes, then deletes the credential, as spec 038 section 3.3 rule 4. |
| `events show <path>` | With no network request: the configuration, the log's results, and the exact events a send would carry now. |

**Where it is kept.** One `0600` file, `<product home>/session-events/credential`,
held and never disclosed as spec 038 section 3.3 rules 1 and 2 state. It is
never a project's hosted credential, never in the host directory, and never
used for anything but section 3.2's request.

**How long it lasts.** The client is to give an access token 600 seconds and a
refresh token one day. The product reads the lifetime from each token
response's `expires_in` and never assumes these figures. It renews late, by
spec 038 section 3.3 rule 3. A person who runs nothing for about a day logs in
again.

**Not on a bound host.** Draft spec 149 R-1 says that once `host login` has
bound a machine to a person, no refresh token of the person's is held there, in
any file of the product home included. This credential holds one. So this spec
keeps it off such a machine now, and 149 needs no exception:

1. `events login` refuses `host-bound`, exit 2, before any request, on a
   machine that `host login` has enrolled (spec 121 section 3.2).
2. `host login`, where the credential exists, revokes and deletes it as `events
   logout` does before it starts its own grant, and says so in one line.
3. The host worker never reads the credential, and a verb on such a machine
   sends nothing. Section 5 says what may change this later.

### 3.8 Scenarios

| Given | Then |
|---|---|
| No `sessionEvents`, or a repository not listed | No connection; no log file. |
| An attempt that ends `failed` | One `outcome` event with section 3.3's members only. |
| `review hold` with a reason and an operator name | One `decision` event; neither text is in any sent byte. |
| aicortex down, then a later verb | Same exit code and chain as with it up; the later verb sends the same bytes. |
| The answer is lost after aicortex stored the event | The resend answers `duplicate`; no third send. |
| The log is deleted, then a verb runs | One line says events start now; no earlier record is sent, an erased one included. |
| The sign-in has lapsed | `not-sent`, the line says to log in; the events go after `events login`. |
| The issuer does not know `clientId` | `events login` exits 2 naming the client; nothing is stored. |
| The token also carries `memory.read` | `events login` refuses, exit 2; nothing is stored. |
| `events login` on a machine `host login` has bound | Refused `host-bound`; no request is made. |
| `host login` where the credential exists | It is revoked and deleted first; no file under the product home holds its refresh token. |
| `sessionEvents` in the project declaration | Nothing sent; one line names the layer; the run goes on. |

### 3.9 Delegated and hosted runs

A decision relayed to a host runs the same local verb, but on a machine that
`host login` has bound, so it sends nothing (section 3.7). No hub starts a run
(spec 121). A delegated run (draft spec 154) sends nothing until its own spec
says otherwise: it runs under another person's authority.

### 3.10 These are not evidence

An event is an unsigned report that proves nothing about the run. No verb,
member, log word or document of this product calls one a receipt, an
attestation, a submission or evidence, and none is accepted as one.

### 3.11 The amended specs

Spec 001 section 3.12's aicortex item gains the land or hold decision beside
the outcome summary, both per attempt, since a run has no closing record; its
sections 3.2, 3.8 and 4, and spec 005 section 4, are historical where they say
this side builds nothing. Spec 002's `home.json` gains `sessionEvents`. Spec
006 gains the three verbs. Spec 121 section 3.2's `host login` gains the
deletion of section 3.7.

## 4. Out of scope

- Reading or recalling anything from aicortex, or giving a session a memory.
- Sending receipts, run records or decision bundles (specs 038 and 123).
- Acceptance results, judge verdicts, questions, loop stops and deliveries.

## 5. Resolved decisions

**2026-12-22 (owner's decision): plain session events, in a spec here.** The
owner decided that aicortex 033's AC-2 asks for "a real producer", that
statecraft-cli posts plain session events, not receipts, that 033 D-2 does not
bar this, and that it needs a spec here.

**2026-12-23 (owner's decision, item 127, "as recommended"): items 2 to 11.**

- *What is sent* (items 2, 3, 4): outcomes and land or hold decisions, no usage
  and no reason. Cost: a recalled decision does not say why. An operator's
  reason is free text that can hold anything, so a switch for it would be its
  own spec.
- *The sign-in* (items 5, 6): the person's own, through a native client
  aicortex declares for this product. A machine client is its own subject
  there, so the person could not recall what it sent. `aicortex-cli` was
  refused as it also carries read and delete.
- *When* (items 7, 8, 9): after the record is written, never during a run; a
  later verb sends what failed; a lost log begins again at now. Cost: a verb
  can take up to 5 seconds longer while aicortex is unreachable, and events
  waiting in a lost log are lost, which is better than restoring one the person
  erased.
- *Delegated runs and the names* (items 10, 11): a delegated run sends nothing;
  the names stand as written.

**2026-12-23 (agents' choice, not an owner decision): a producer may post
with the person's device sign-in, for writing only.** aicortex records the same
answer as its 033 D-6. Section 3.7 is written on it.

**2026-12-23 (owner's decision, item 128, "182: lift F-08"): one-way sending
only.** Former section 6 item 1. Cost: a project's activity leaves the machine
once a person turns it on, and there is a new sign-in to keep safe.

**2026-12-23 (owner's decision, item 128, "182: 12 a now, b later"): a machine
that is also a host.** Former section 6 item 12. The credential is never held
there (section 3.7), so a person whose own machine runs the host sends no
events from it, relayed decisions included. An exception for a sign-in that
can only write to aicortex may follow as a change to draft spec 149, which
returns to the owner.

**2026-12-23 (implementation): the client first.** Built: the `sessionEvents`
member, the credential's own file, the scope check, and the one request with
the meaning of each answer. No verb uses them yet, so nothing can be sent. The
scope check reads the token's own `scope` claim beside the response's, because
the token is what aicortex reads.

**2026-12-23 (implementation): the verbs and the send.** Built, on the client
above. A log's first line also names the chain's last record when it began: a
time names a second, and a record of the same second may be older. A withheld
event's line has its record's hash and the reason, not the event, which would
put the secret in the log. One lock covers the credential and the logs, so a
send cannot restore a credential being deleted. `host login` deletes the
credential before its grant and again once the machine is bound. Live use
still waits for aicortex to declare the client (section 3.7).

## 6. Open for the owner

Nothing.

## Verification

No command exists yet. The implementing change writes the tests for section
3.8's rows and names their commands here.
