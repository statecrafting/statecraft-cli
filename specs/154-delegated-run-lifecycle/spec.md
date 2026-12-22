---
id: "154-delegated-run-lifecycle"
title: "A delegated run's attempts each run under a cell-signed Execution block and need the hub, and a run with no delegation stays the local run it is today"
status: draft
implementation: pending
created: "2026-12-12"
summary: >
  The platform's design 12 (agent delegation) runs agent work under a chain
  of two blocks the cell signs. This spec is this product's half of the
  second one, the Execution block, written to say the same as the
  platform's draft 028. Before each attempt of a delegated run, `run` asks
  the cell to mint that attempt's block; it renews the block while it needs
  it, and stops when the delegation is revoked or its Root ends. A
  delegated run has a unique run id, so the spec a run is for is recorded
  and no longer read from the id. A run with no delegation stays the local
  run it is today and needs no hub. Delivery under a delegation waits for a
  platform spec that is not written. Every choice of substance is open in
  section 6.
amends:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "038-hosted-client"
  - "048-run-operations"
  - "063-land-verbs"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "123-run-record-submission"
  - "135-return-file-digest-and-revision-run"
depends_on:
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "038-hosted-client"
  - "048-run-operations"
  - "050-local-halt"
  - "063-land-verbs"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "084-the-run-commits-the-candidate"
  - "087-rework-after-failed-delivery"
  - "121-host-mode-and-hub-login"
  - "123-run-record-submission"
  - "127-host-signing-key"
  - "135-return-file-digest-and-revision-run"
  - "149-host-key-auth-no-refresh-token"
  - "150-host-request-and-commit-key"
  - "151-envelope-delegation-via"
  - "168-provider-account-pool"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Before each attempt of a run started under a Root is launched, run obtains from the cell an Execution block for that run and attempt on this host and records the delegation id, the chain digest and the block's members in the attempt's intent; the mint is the last step before the intent and follows account placement; a block that does not name this host and key, repository, spec, run, attempt, provider and account reference refuses the attempt before its intent."
    anchor: "3-1-a-delegated-attempt"
  - id: "R-2"
    kind: requirement
    text: "An Execution block serves one attempt only: a retry, continuation or rework is a new attempt of the same run and gets a new block; a renewal request names the delegation, the repository, the run and the attempt, and nothing else, and yields a block for that same attempt; once a later attempt is recorded that block is for submission only, the product accepts it with fewer operations than the attempt asked for, and nothing is run under it."
    anchor: "3-2-one-block-per-attempt"
  - id: "R-3"
    kind: requirement
    text: "When the cell cannot be reached or cannot decide, a delegated attempt is refused hub-required, and when the cell refuses the block it is refused with the cell's word; either way exit 2, no attempt intent is written and no attempt is spent, and no offline path launches one."
    anchor: "3-3-the-hub-is-required"
  - id: "R-4"
    kind: requirement
    text: "A delegated run's delivery uses only installation tokens the cell mints for the attempt's lease, a token renewed within the lease when it nears its hour; no token reaches an output, a record, a commit or the supervised process, and none is used after the lease; while the platform has no route that mints one, land open and land arm on a delegated run are refused github-token-unavailable before any write, and never fall back to the operator's credential."
    anchor: "3-4-the-github-token"
  - id: "R-5"
    kind: requirement
    text: "No commit of a delegated run carries a delegation trailer or names the delegation."
    anchor: "3-5-commits"
  - id: "R-6"
    kind: requirement
    text: "The product proposes no branch prefix; every push of a delegated run is refused branch-outside-prefix, before any network write, unless the branch starts with the `branchPrefix` of the attempt's Execution block."
    anchor: "3-6-the-branch-prefix"
  - id: "R-7"
    kind: requirement
    text: "A delegated run's submissions present the attempt's chain, signed by the host key and with no bearer, so the cell records via; a delegated registration and a delegated intake each name `spec`, the block's, at the top level of the registration body and of the `submission` JSON; a delegated registration names `branch`, the branch the revision is on, under the Execution block's `branchPrefix`; the product sends none without these members; a registration presents the chain of the attempt that made the revision, and always names `base`; an attempt's base is registered under that attempt's chain with no `base` member, which names no author, and the attempt's own records go to it only once the attempt's revision is registered, and each evidence submission holds the records of one attempt and presents that attempt's chain; the product never writes via, and records locally the chain digest via will carry."
    anchor: "3-7-submissions-carry-via"
  - id: "R-8"
    kind: requirement
    text: "A run with no delegation is valid locally as today: it keeps its run id, requests no Execution block and no installation token, submits only as a direct submission, and never becomes delegated."
    anchor: "3-8-the-chainless-local-run"
  - id: "R-9"
    kind: requirement
    text: "A person's run or loop run under their own Root is placement, not run.dispatch: no verb sends or accepts run.dispatch, and spec 050's dispatch scope still stops loop run."
    anchor: "3-9-not-run-dispatch"
  - id: "R-10"
    kind: requirement
    text: "On a delegated request the hosted client compares the body's error member, byte for byte, with the words of section 3.3 under any 4xx or 503 status and hands a match to the run, which acts on the word and never on the status: after `delegation-expired` it asks once for a renewal and continues under the block if the cell signs one; after `delegation-revoked`, or a refused renewal, it makes no further request under that chain and stops."
    anchor: "3-10-expiry-and-revocation"
  - id: "R-11"
    kind: requirement
    text: "A delegated run's id is its spec id, a dot and 32 lowercase hexadecimal characters from the operating system's random source, chosen when the run starts and used in the local chain and at the cell alike; every attempt intent of a delegated run records `spec`, and every reader takes the spec of a run from that member when it is present and never from the run id; a run without the member is read as today."
    anchor: "3-11-the-run-id-and-the-spec-it-is-for"
  - id: "R-12"
    kind: requirement
    text: "loop run under a delegation starts and continues only runs of that delegation, and a `delegation-lease-held` or `rate-limited` answer to a mint stops it `waiting` with that word, starting nothing."
    anchor: "3-12-the-loop-under-a-delegation"
  - id: "V-1"
    kind: verification
    text: "Against a fake cell that replays the platform's shared vector: the first mint of a delegation on this host carries the bearer and no chain_digest, and a later mint and a renewal carry no bearer; each attempt records its own block; a mint whose answer was lost is repeated with equal members, and a later launch takes the next number; an unreachable cell refuses hub-required with no attempt recorded and nothing prepared for a new run left behind; a block naming another host, a push outside the prefix and a registration naming no branch are refused; every delegated registration and intake carries the block's spec; records of two attempts on one base go in two submissions, each under its own attempt's chain; with no sign-in an attempt's base is registered under its chain with no `base` member in the request, its revision with one, and a receipt that names no base is sent with the attempt's recorded base; an attempt's own records are held as `candidate-not-registered` until its revision is registered, a later attempt or not, and then sent; a revision once registered is not registered again under a renewed chain; after a later attempt an earlier one is renewed with fewer operations, its revision is registered under that block, and nothing else is sent or run under it; `delegation-expired` leads to one renewal naming delegation, repository, run and attempt, and `delegation-revoked`, in a `403` or a `404`, to a stop with no further request; `delegation-lease-held` stops the loop `waiting`; two runs of one spec have different ids and every reader of section 3.11 names the one spec; no token, bearer or account label appears in any output, request body or record sent; a chainless run keeps its id, requests no block or token and submits no chain."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/record.rs"
      - "crates/statecraft-run/src/session.rs"
      - "crates/statecraft-run/src/spec_return.rs"
      - "crates/statecraft-loop/src/lib.rs"
      - "crates/statecraft-land/src/lib.rs"
      - "crates/statecraft-hosted/src/api.rs"
      - "crates/statecraft-cli/src/commands.rs"
      - "crates/statecraft-cli/src/launch.rs"
      - "crates/statecraft-cli/src/record_submission.rs"
---

# 154: A delegated run's lifecycle, and the chainless local run

## 1. Purpose

The platform's design 12 (agent delegation), adopted 2026-12-11,
statecrafting/statecraft #160 (894672d), runs agent work under a person's
delegation: a chain of two blocks, both signed by the platform issuer.

| Block | Signed when | Holds |
|---|---|---|
| Root | After the person confirms a `delegation.grant` act | Tenant, the person's `sub` and generation, the role relied on, the repositories and specs in reach, the closed list of operations, a delegation id, `notAfter` (a week at most) |
| Execution | Once per attempt, when a host asks, and again at each renewal | The Root's digest, one repository, one spec, one run and attempt, a branch prefix, the host (spec 127 host id and key), the provider, an opaque account reference, the operations the attempt needs, the lease (at most 4 hours, never past the Root) |

No approved spec says how a host asks for an Execution block. The
platform's half is its draft 028; this is the host's half. The owner
directed on 2026-12-22 (item 32 of that day's decisions) that the two are
drafted together. That settles the direction only: both texts still come to
the owner, and neither is in force before ratification.

**How to read section 3.** It is written as the recommendations of section 6
read. Each open item says which text changes if the answer is another.

A delegated run exists against a fake cell only until the platform lifts its
own block. Platform spec 026, approved, holds the conditions, and the
constant is `DELEGATION_ADMITTED`; until a change lifts it every delegated
request is answered `delegation-not-admitted`.

## 2. Territory

This spec establishes no file. The implementing change extends
`crates/statecraft-run/`, `crates/statecraft-loop/`,
`crates/statecraft-land/`, `crates/statecraft-hosted/` and
`crates/statecraft-cli/`, and declares those edges when this spec is
ratified; this draft carries none.

## 3. Behavior

### 3.1 A delegated attempt

A run is **delegated** when it is started under a Root the person holds
(section 6 item 1); otherwise it is chainless (section 3.8). Which it is, is
fixed when the run starts and recorded in its first intent. A retry, a
continuation and a rework read it from the record and take no flag.

**The order.** For each attempt of a delegated run, `run`:

1. makes every check it makes today;
2. places the attempt on one provider account (spec 168 section 3.3);
3. prepares and admits the boundary;
4. mints the block;
5. writes the intent, then launches.

The mint comes last so that a local refusal spends nothing at the cell.
Preparation is recorded as it is today, whatever the mint answers. A judge
session (spec 082) is not an attempt and mints nothing. `run --dry-run`
sends nothing: it reports that a block would be asked for, and the run id as
assigned at the launch.

**The mint.** `POST /api/executions`, with exactly these members:

| Member | Value |
|---|---|
| `delegation` | the delegation id |
| `repository` | the repository id of the committed `.statecraft/hosted.json` |
| `spec` | the spec id |
| `run`, `attempt` | the run id of section 3.11 and the attempt's number |
| `provider` | `anthropic` or `openai`, spec 168's two words |
| `providerAccount` | the placed account's random `reference`; `default` for spec 101's single token |
| `operations` | the words of the platform's closed list this attempt needs |

The account's label is never sent. Nor is a tenant, a time, a lease or a
branch prefix, which are the cell's to set. The host id is only in the
signed request. No separate call registers the run: the first mint creates
the cell's run record.

**Who is calling.** Every call is signed under `host.request` by the host's
current key (spec 150), with no `chain_digest` and no chain header, since no
chain exists yet.

- The first mint of a delegation on this host also carries the person's
  bearer from `hosted login` (spec 038), whose `sub` is the Root's person.
  That ties the host to the person, which a host key alone does not.
- Every later mint and every renewal is signed by the host key alone.
- The product sends the bearer when it holds no record that this host was
  tied to this delegation, or after `delegation-host-unbound`. With no
  usable login it refuses with that word and names `hosted login`.

**The answer.** `201` or `200` with `{"chain": "<value>"}`. The product
reads the block from it and refuses one that does not name this host's id
and current key, or whose repository, spec, run, attempt, provider, account
reference or operations differ from what it sent: `execution-block-mismatch`,
exit 2, before the intent. This check is advisory, as design 12 makes every
verification on a host, and never replaces the cell's.

**The header's length.** The platform draft proposes at most 7,680 bytes for
the whole `Statecraft-Delegation-Chain` line, name and line end included,
refused both when the grant is requested and at any request that presents it
(its B-9, open there as O-14). The mint carries no chain, so a run could do
its work and then fail to register it. The product therefore measures the
line when it reads the mint's answer, refuses a longer one
`execution-block-mismatch`, and never sends one. The number rests on an
nginx default of 8 KiB a line that nobody has verified; it follows the
platform's text if that changes.

**The record.** The attempt's intent (spec 003 section 3.3) gains `spec`
(section 3.11) and `delegation`: the delegation id, the chain's digest and
the block's members. A renewal is recorded as evidence of the attempt with
the new digest and lease. The chain's bytes stay beside the attempt's launch
records and never enter the chain of records.

**A lost answer.** Before it sends a mint the product keeps the request's
members in the product home, outside the directories a launch creates. It
repeats a mint whose answer was lost once, with equal members, a new nonce
and a new signature; the cell answers an equal repeat with the stored block.

**A number minted but never launched** is left behind (section 6 item 13).
The next launch places its account afresh and takes the number after the
highest one the run has recorded or sent. The cell needs only a higher
number, so it accepts the gap. The local record then has one too, so the
four places that number an attempt by counting (`session.rs:633` and
`attempt.rs:177` in `statecraft-run/src/`, `launch.rs:556` and
`dry_run.rs:561` in `statecraft-cli/src/`) take the highest number instead.
A run whose first attempt was never launched has no local record, and the
next invocation starts a new run id. The block of a number left behind is
still live at the cell, so it holds other hosts off the spec until its lease
lapses, 4 hours at most.

### 3.2 One block per attempt

A block never serves another attempt. A retry, a continuation (spec 048) and
a rework (spec 082) are new attempts of the same run and each gets a new
block. A revision (spec 135) is a separate run, so under a delegation it is
a new delegated run.

**A renewal** is `POST /api/executions/renew` with exactly `delegation`,
`repository`, `run` and `attempt`. A run and attempt alone would be
ambiguous between repositories. The cell reads everything else from its own
record; the old chain is not presented. It renews after a lapse and never
past the Root. A Root is renewed only by a new `delegation.grant` act.

**After a later attempt** of the run is recorded, a renewal of an earlier one
gives a block for submission only (platform O-13, section 6 item 14). It
needs no new member: its `operations` are at most
`repository.revision.register` and `evidence.submit`, so the cell refuses
anything else under it. The product accepts a renewed block whose operations
are fewer than the attempt asked for. It refuses one with an operation it did
not ask for, or with any other member changed but the times and `hostKey`. It
runs nothing under such a block: no launch, no continued attempt, no push, no
hub call. The block takes no lease. It holds no other host off the spec, and
another host's lease does not refuse it.

**When.** The verb that submits asks for a renewal when the attempt's lease
has ended, since no supervisor runs then. The supervisor renews while the
attempt runs, once half of the time from the block's `issuedAt` to its
`notAfter` has passed. An attempt's budget may be a day
(`MAX_BUDGET_SECONDS`) and a lease is 4 hours at most, so a long attempt
renews more than once. A renewal sent earlier returns the current block and
does no harm. A block that already ends with the Root also comes back
unchanged, and the product then asks no more.

**The key.** The product reads the host's current key from disk for each
request it signs. `host key rotate` deletes the retired seed, so after a
rotation the old block cannot be used. Before it signs under a chain, the
product compares the block's `hostKey` with the current key and renews first
when they differ. Until the owner root enrols the new key the cell answers
`host-request-invalid`, and the attempt is treated as in section 3.10
rule 3.

### 3.3 The hub is required

Only the cell signs an Execution block (design 12, decision 7). The
chainless run is the only offline path; spec 083 section 4's "The hub and
the phone" no longer excludes the hub from a delegated run.

The product acts on the word:

| The cell | At a mint, `run` refuses with | What the product does |
|---|---|---|
| no answer, `503`, `500`, `host-request-replay-capacity`, or an answer it cannot read | `hub-required` | nothing more; the same command may work later |
| `delegation-lease-held` | that word | another host of this person holds the spec: `run` ends, `loop run` stops `waiting` (section 3.12) |
| `rate-limited` | that word | as `delegation-lease-held` |
| `delegation-host-unbound` | that word | sends the bearer once if it had not; else names `hosted login` |
| `delegation-expired` | none, if the renewal is signed | the attempt is recorded and lapsed: renews once (section 3.10) |
| `delegation-revoked`, `delegation-scope`, `delegation-invalid`, `delegation-not-admitted`, `host-request-invalid`, `host-request-malformed`, `body-too-large`, `execution-request-invalid` | that word | stops |

Every refusal is exit 2 with no attempt intent written and no attempt spent.
When it is a run's first attempt, the workspace and branch prepared for it
are removed. A listed word is passed through unchanged; any other body is
never printed, and its answer reads `hub-required` with the status.
`delegation-lease-held`, `delegation-host-unbound` and
`execution-request-invalid` are the platform draft's own words, open there
as its O-9.

### 3.4 The GitHub token

**Nothing mints these tokens today.** No platform route exists or is drafted.
Platform specs 017 section 4 and 026 section 3.4 and draft 028 section 4 all
leave them to the GitHub projection's own spec, which is not written. R-4
and this section depend on it, and are written from design 12 only.

- The tokens are GitHub App installation tokens for the attempt's lease,
  each narrowed to the one repository and to contents and pull-request
  permissions, and valid at most an hour. A long attempt renews the token
  within the lease (platform 017 O-8).
- They are the only GitHub credential a delegated run's delivery uses:
  `land open` pushes and opens its pull request with them, not with the
  operator's.
- Each is held as spec 038 section 3.3 holds a credential. It appears in no
  output, record, receipt or commit, never enters the supervised process,
  and is not used after the lease. That GitHub honours it for the rest of
  its hour is design 12's stated residual.

**Until that spec exists** `land open` and `land arm` on a delegated run are
refused `github-token-unavailable`, exit 2, before any write. They do not
fall back to the operator's credential. A delegated run can then be built,
accepted and judged, but not delivered.

### 3.5 Commits

No commit of a delegated run carries a `Statecraft-Delegation:` trailer or
names the delegation; design 12 dropped the trailer for `via`. The run id a
commit message or pull request body may carry is not the delegation.

### 3.6 The branch prefix

The cell sets the prefix, `statecraft/<run>/` with its trailing slash, and
the product proposes none. It covers every branch a delegated run pushes:

| Push | Branch |
|---|---|
| `land open`, first delivery | `statecraft/<run>/<attempt>` (spec 082 section 3.9) |
| the completion commit (spec 085) | the same branch, in the same push |
| a redelivery by a later attempt (spec 087) | the branch first delivered, so an earlier attempt's number |

`statecraft/<run>/work` is a local branch and is never pushed. `land ratify`,
`land push` and `land restack` push a person's branch and are no part of a
run.

GitHub cannot narrow a token to a branch, so this is a check of this
product's: a push of a delegated run is refused `branch-outside-prefix`,
exit 2, before any network write, unless the branch starts with the block's
`branchPrefix`, compared as text.

### 3.7 Submissions carry `via`

A delegated run's submissions are spec 038's registration and spec 038's and
123's evidence. They stay the operator's explicit verbs; no loop step sends
one. For a delegated run each request presents the attempt's chain, is
signed under `host.request` with that chain's digest, and carries no bearer.

- **The branch.** A delegated registration names `branch`, the branch the
  revision is on, which starts with the block's `branchPrefix`. The cell
  refuses one naming no branch, or another branch, `delegation-scope` with
  nothing written, and otherwise records it in `via.branch` as claimed
  (platform 019 B-5). The product sends no delegated registration without
  it.
- **The spec.** Every delegated registration and intake carries `spec`, the
  spec id of the block, spelled as at the mint: at the top level of the
  registration's JSON body, beside `commit`, and at the top level of the
  intake's `submission` JSON, beside `repository` and `revision`, never
  inside `manifest`. The cell compares it with the block and answers
  `delegation-scope` when it is absent or another. This depends on the
  platform's draft amendment of its spec 017 (O-11 there), which is not
  merged; the owner approved the member as the direction on 2026-12-22
  (item 30). A direct submission sends none.
- **Which chain, a revision.** A revision is registered under the chain of
  the attempt that made it, since spec 170 reads the author from it. When
  that attempt's lease has ended the product renews it first, also after a
  later attempt (section 3.2). Only the end of the Root or a revocation
  closes that way. The request always names `base`, the attempt's recorded
  base commit, even where a receipt names none; a commit equal to the
  attempt's base is registered as a base. The product registers a commit
  once and keeps the `RevisionId`: `via` is part of the id and holds the
  chain's digest, so registering again under a renewed chain would make a
  second revision.
- **Which chain, evidence.** A submission holds the records of one attempt
  and presents that attempt's chain (section 6 item 15). Today
  `hosted submit-records` groups records by the revision they name and not
  by attempt, so two attempts on one base share a group
  (`record_submission.rs`, `plan`). A delegated run's groups are therefore
  split by attempt as well, and a revision shared by two of them is
  registered once. The segment lists the hashes and marks of the whole
  range, whatever attempt each is from, and stays in the last submission,
  under that submission's chain. It makes no attempt's record another's.
- **A base** (section 6 item 16). An attempt's own records, its intent first,
  are submitted against its base, a commit it did not make. The attempt
  registers its base under its own chain, with its branch, on which the base
  is an ancestor, and with no `base` member. A registration with no `base`
  names no author: its `via` says who submitted the commit, not who wrote
  it. Draft 184 section 3.5 gives spec 170 that reading. Later attempts on
  the same base use the kept id. No sign-in is needed.
- **The revision first.** A decision bundle starts at the revision's own
  registration and carries nothing earlier, and spec 170 section 3.4 reads
  the author's session from the attempt's outcome, which is on the base. So
  an attempt's own records are sent only after its revision is registered.
  Until then they stay local, withheld as `candidate-not-registered`. They
  are sent without one only when the attempt can have none, because it did
  not complete. A later attempt does not release them: the earlier one's
  revision may still be registered (section 6 item 14), and its bundle would
  then lack them. Records still held when the Root ends or is revoked go by
  the person's own sign-in, as a chainless run's do.
- **One run at a time.** `hosted submit-records` under a delegation needs
  `--run` and sends only that run's records.
- **`via`** is the cell's. This product never writes it, and the digest
  section 3.1 records is the one `via.chain` carries.

### 3.8 The chainless local run

Design 12: "A run with no delegation stays valid locally; it cannot submit
as delegated and gets no GitHub token." A run started without a Root is the
run spec 003 describes today and needs no cell. It keeps today's run id,
records no delegation, requests no block and no token, delivers with the
operator's credential, submits (if at all) directly with no chain, and is
never made delegated after it starts.

### 3.9 Not `run.dispatch`

`run.dispatch` is the cell asking a host to start a run, refused
`dispatch-not-admitted`. A person's `run` or `loop run` on their own host
under their own Root is placement, not dispatch, and no verb sends or
accepts `run.dispatch`. Spec 050's local `dispatch` halt scope is unchanged
and still stops `loop run`, delegated or not. No verb records a decision, an
answer or an approval as made under a delegation.

### 3.10 Expiry and revocation

The cell keeps expiry and revocation apart because a host acts differently
on each: it renews after expiry and stops after revocation (platform 017
section 3.2). A refusal answers `403` in the caller's tenant and `404`
outside it with the same word, so on a delegated request the hosted client
reads the word and hands it to the run. Answers to every other request are
read as today.

1. **`delegation-expired`** (a lapsed lease, or an ended Root): `run` asks
   once for a renewal (section 3.2) and continues under the block if the
   cell signs one. The same word on the renewal means the Root has ended.
2. **`delegation-revoked`** (the delegation or its person revoked, or the
   person's generation changed, platform 020 B-7): `run` makes no further
   request under that chain and stops.
3. A renewal the cell refuses ends the chain's use as rule 2 does. One it
   does not answer is tried again, at most once a minute, until the lease
   ends.
4. **An attempt in flight.** When the lease ends with no new block, or a
   request is refused `delegation-revoked`, the supervisor ends the attempt
   `interrupted`, with the word as the reason (section 6 items 6 and 8).
   Nothing is delivered, and partial work stays local as spec 003 keeps it.
5. **A run ends when its Root ends.** No later attempt of it can be minted,
   under any delegation. Its record stays, and a new grant starts a new run
   from the current base (section 6 item 12). Recording how an already
   delivered pull request ended needs no block and still works.

### 3.11 The run id and the spec it is for

**The id.** Today a run's id is its spec's id, or `<spec-id>.<return-id>`
for a revision (spec 135 section 3.4). Two hosts building one spec would
then send the cell the same run and attempt and share a branch prefix, which
design 12 forbids. So a delegated run's id is `<spec-id>.<32 lowercase
hex>`, 128 random bits, chosen when the run starts. It is the run's id in
the local chain too, so `via.execution.run` names the signed record it is
about. A delegated revision has the same form, and its return is read from
`detail.revise`.

**The member.** Every attempt intent of a delegated run records `spec`, the
spec id. A reader takes the spec of a run from that member when it is
present. Without it the run is read as today, so existing runs and chainless
runs keep their ids and their meaning, and nothing is migrated.

**The readers.** `spec_of_run` becomes the only place that turns a run into
its spec, and `detail.revise`, not the run's name, becomes the only test for
a revision. Read at `a290caf3`; paths are under `crates/`:

| Reader | What it assumes | What must change |
|---|---|---|
| `statecraft-run/src/spec_return.rs:67`, `:79` | `spec_of`, `spec_of_run`: the id less a recorded return id, else the id | read the recorded `spec` first |
| `statecraft-cli/src/launch.rs:571` | derives the spec from the id before the intent exists | the launch plan carries the spec |
| `statecraft-cli/src/application.rs:1092`, `:1101` | the run id is the spec id or the revision's name | choose or look up a delegated run's id |
| `statecraft-cli/src/application.rs:871` | an id that is not its spec's id is a revision, so not reworkable | test `detail.revise` |
| `statecraft-cli/src/application.rs:882` | `--rework` needs the run id equal to the spec id | compare the run's recorded spec |
| `statecraft-cli/src/application.rs:1428` | `attempt.retry` passes the run id as the spec to run | pass the run's spec, and the run to append to |
| `statecraft-cli/src/completion.rs:168` | the completion commit edits `specs/<run id>/spec.md`, refreshes and names it | use the run's spec for all three; keep the run id for the exchange directory |
| `statecraft-cli/src/delivery.rs:166` | the pull request's `Statecraft-Spec` line prints the run id | print the run's spec |
| `statecraft-cli/src/delivery.rs:412` | an id that is not its spec's id is titled as a revision | test `detail.revise` |
| `statecraft-cli/src/loop_run.rs:478`, `:485`, `:491` | `--spec` filters on run ids, other ids are skipped as revisions, and the spec is the run id | filter on and report the run's spec; test `detail.revise` |
| `statecraft-cli/src/loop_run.rs:522` | a spec's latest run is the run with its id | the last run recording that spec (section 3.12) |
| `statecraft-cli/src/dry_run.rs:560`, `:567`, `:630` | the run id is the spec id | report the id as section 3.1 says |
| `statecraft-run/src/spec_return.rs:643`, `:746` | a revision's run has the name built from its return | find it by its recorded return |

These already ask `spec_of_run` and need no change of their own:
`judging.rs:505`, `trajectory.rs:249`, `completion.rs:57`, `delivery.rs:411`,
`attestation.rs:283` and `application.rs:327`, all in `statecraft-cli/src/`.
The trace projection and the outcome report read the spec from the intent's
contract and the outcome's `specId`. The run id stays only a name for
workspaces, references and record directories, and the new form is valid in
each.

### 3.12 The loop under a delegation

1. **Which runs.** `loop run` under a delegation passes it to each `run` it
   starts. A spec's latest run is then the latest one of that delegation;
   with none it starts one. Delivered runs are still carried to their end
   first (spec 083 section 3.4), whichever kind they are. Another run of the
   spec that has not ended is section 6 item 9.
2. **Waiting.** `delegation-lease-held` and `rate-limited` stop the loop
   `waiting` with that word as the reason, exit 1. It does not sleep, and
   it does not take the next spec. A caller that invokes it again waits at
   least 5 minutes. The cell never says how long the lease has left.
3. **A person is needed.** `delegation-host-unbound`, `delegation-revoked`
   and `delegation-expired` from a renewal stop it `operator-required` with
   that word.
4. **Arming.** The loop stops `operator-required`, `land-arm-delegated`,
   where a chainless loop would call `land arm` (section 6 item 4).
5. Every other word of section 3.3 or 3.4, `hub-required` and
   `branch-outside-prefix` included, stops it `refused`, as any refusal does
   today.

### 3.13 The amended specs

- **003**: a unit of work may have more than one run, and the intent gains
  `spec` and `delegation`. One attempt is still live per repository.
- **006**: `run` and `loop run` gain `--delegation <id>`.
- **038**: the client gains the two routes, a delegated request with no
  bearer, `branch` on a registration, `spec` on a registration and an
  intake, and section 3.10's reading of words.
- **048**: a retry or continuation of a delegated run mints first.
- **063** and **082**: `land open` and `land arm` on a delegated run follow
  sections 3.4 and 3.6; a rework finds its spec by section 3.11.
- **083**: section 3.12; its stop reasons gain the words named there.
- **123** sections 3.5 and 3.6: a delegated run's groups are split by attempt,
  its candidates are registered with `base` and its bases without, and
  `candidate-not-registered` joins the local reasons.
- **135** section 3.4: a delegated revision's run id is section 3.11's.

No acceptance command is replaced, so there is no `amends_verification`.

## 4. Out of scope

- The platform's side of both routes, its run record, bounds, retention and
  the lease between hosts (platform draft 028).
- The cell placing waiting attempts on hosts with headroom, and the headroom
  signal; provider terms.
- The route that mints a GitHub token, and a GitHub ruleset for the prefix.
- What a bound host sends outside a delegation (draft 149 section 6 item 6).
- Moving a run to another host: a run's record lives in one host's chain, and
  another host starts its own run.
- Splitting or shortening the chain header.

## 5. Resolved decisions

**2026-12-11: the adopted design's rules are not reopened here:** the hub,
one block per attempt, a token per lease, no trailer, the prefix check, the
chainless run, and placement is not `run.dispatch`.

**2026-12-16: the lifecycle follows the platform's chain rules.** Platform
017 section 3.2 puts the Root's digest in the Execution block, caps the
lease at 4 hours and never past the Root, renews a block from the Root and
the cell's run record, and keeps expiry apart from revocation (R-10); 017
O-8 renews the hour-long token within the lease (R-4); 019 B-5 requires
`branch` on a delegated registration (R-7); 020 B-7 ends a chain when the
person's generation changes.

**2026-12-22 (owner's decision, item 32): the two texts are drafted
jointly.** One platform amendment covers minting an Execution block, and it
and this spec agree. Both still come to the owner; no choice in section 6 is
settled by it.

**2026-12-22 (record, not an owner act): what the two sessions agree to
recommend.** Two routes; the bearer once per delegation and host; a renewal
that names four members; a prefix the cell sets; a run record the first mint
creates; unique run ids; a rework as an attempt and a revision as a run;
placement before the mint; and a run that ends with its Root.

**2026-12-22: the delegation words on a registration are read here.** Draft
155 R-4 asked for them, but only a delegated run of this spec sends such a
request, so 155 could not have been completed alone. R-10 carries it.

## 6. Open for the owner

Numbers are kept so that references to them hold. Item 7 is settled.

1. **How a run is started under a Root.** Recommendation: `run --delegation
   <id>`, also on `loop run`, and never a committed setting, since a Root
   lives a week. Consequence: without the flag a run is chainless.
2. **The run id** (platform O-5). Recommendation: section 3.11's, one id at
   the cell and in the local chain. Consequence: the thirteen readers in that
   section's table change. The alternative, today's id with the host
   added at the cell, leaves two hosts sharing a branch prefix.
3. **Who sets the branch prefix** (platform O-4). Recommendation: the cell,
   as `statecraft/<run>/`. Consequence: spec 082's branch name is unchanged
   and there is no proposal to refuse. Only that the registered branch
   starts with the signed prefix is settled (platform 019 B-5).
4. **`land arm` in a delegated run.** Recommendation: the loop stops and asks
   a person (section 3.12 rule 4). Consequence: a delegated loop never
   merges alone.
5. **The candidate's author.** The signature is settled by spec 150: a
   usable commit-signing key signs the delivered commits. The author is
   still the operator, and design 12 wants the Agent App's bot.
   Recommendation: amend spec 082 for the author when the GitHub projection
   names the bot. Consequence: until then a delegated commit names the
   operator as its author.
6. **A lease that lapses while an attempt runs.** Platform 017 settles that
   a lapsed lease needs a new block. Recommendation: renew from half the
   lease; at a lapse the renewal is the last chance, and without a block the
   attempt ends `interrupted`. Consequence: a cell unreachable for half a
   lease ends the attempt. The alternative, running on and only stopping
   delivery, lets two hosts work one spec.
7. **Delivery after the lease. Settled** by platform 017 section 3.2: it
   needs a new block, and with it a new token. `land open` renews first.
8. **An attempt in flight when its delegation is revoked.** Recommendation:
   end it `interrupted` at the next refused request and deliver nothing.
   Consequence: it runs on until that request, which is at most half a lease
   away.
9. **Which run a repeated command continues.** Recommendation: `run
   <spec-id> --delegation <id>` adds an attempt to that delegation's latest
   run of the spec, as `run` does today, and starts a new run when there is
   none or its pull request has ended. A loop that finds another run of the
   spec that has not ended, chainless or of another delegation, stops
   `operator-required`, `other-run-open`, unless that run's Root has ended.
   Consequence: no spec is built twice at once on one host. The alternative,
   a new run each time, is simpler and loses the retry.
10. **The bearer** (platform O-3). Recommendation: once per delegation and
    host, then the host key alone, for minting, renewal and delegated
    submissions. Consequence: a loop runs unattended after one login. That
    login's refresh token stays in the product home until `hosted logout`
    (draft 149 section 4), so a person who wants none on the host logs out
    after the first mint. With the bearer on every call instead, section
    3.1's "Who is calling", R-7 and V-1 change, and the login must stay.
11. **What a loop does when another host holds the spec.** Recommendation:
    stop `waiting` (section 3.12 rule 2). Consequence: whatever starts the
    loop again decides how long to wait. The alternative is to try again
    every 5 minutes inside `wait_seconds`; it needs no outside caller, but
    gives the driver a retry of its own, which spec 083 section 3.5 rule 3
    rules out.
12. **A run that outlives its Root** (platform O-12). Recommendation: it ends
    (section 3.10 rule 5). Consequence: work not delivered within the week
    is started again under a new grant. The alternative, continuing under a
    later grant, needs the cell to keep a history of delegations per run.
13. **A number minted but never launched.** After a crash or a lost answer
    the cell may hold attempt `n` with one account while the next launch
    would place it on another, and it refuses a repeat that differs,
    `delegation-scope`. The cell accepts skipped numbers, so no platform
    change is needed either way. Recommendation: leave `n` behind and take
    the next number (section 3.1). Consequence: attempt numbers in the local
    record may have gaps, four places that count attempts change, and the
    cell keeps an attempt that never ran, whose block holds other hosts off
    the spec until its lease lapses. The alternative is to use `n` again
    with the kept request, its account included. It leaves no gap, but an
    attempt then waits for an account that is parked while another has
    headroom.
14. **Renewing an earlier attempt to submit its finished work** (platform
    O-13). Registering is the operator's own act, often made the next
    morning, when the attempt's lease has lapsed and a later attempt exists.
    Recommendation: allow it as sections 3.2 and 3.7 are written, on two
    conditions: the block allows nothing but submission, and it takes no
    lease. Consequence: finished work can be registered as delegated until
    the Root ends. Two limits stay open:
    - The cell cannot tell finished work from new. Within the Root's time
      and reach a host can still register new work under the old attempt,
      and the record cannot show it. This product does not do so, since it
      registers a revision only under the attempt that made it.
    - A run's latest attempt, finished and lapsed, is not covered: its
      renewal is an ordinary one, refused `delegation-lease-held` while
      another host holds the spec, and it waits.

    The alternative, no such renewal, means each attempt's work is submitted
    before the next attempt is minted, or never as delegated.

    **If the owner says no, these change and no others:**
    - R-2 loses its last clause, and V-1 its clause on an earlier attempt's
      renewal;
    - section 3.2, "It renews after a lapse and never past the Root" gains
      "never once a later attempt is recorded", and the paragraph "After a
      later attempt" goes;
    - section 3.7, "Which chain, a revision": its last two sentences read
      "A revision whose attempt has lapsed and been followed can no longer
      be registered as delegated: `delegation-scope`, and the product says
      so";
    - item 15's Consequence: an earlier attempt's records are lost to the
      delegated record once its lease has ended.
15. **The chain for evidence that spans attempts.** Recommendation: one
    submission per attempt, each under its own chain (section 3.7).
    Consequence: `via` names the attempt whose records these are, there are
    more requests, and an earlier attempt's records need item 14's renewal.
    The alternative is to send everything under the latest attempt's chain.
    It needs no old lease for evidence, but the cell would sign that
    attempt's name to another attempt's records.
16. **Who registers an attempt's base** (platform O-15). A registration's
    `via` names an attempt, and spec 170 section 3.3 condition 2 reads that
    attempt as the author of the commit. No attempt made its base.
    - (a) The attempt registers its base under its own chain, with no `base`
      member, and such a registration names no author.
    - (b) A base is never registered under a delegation. A person's sign-in
      registers it directly, and the attempt submits its records to it under
      its own chain.

    Recommendation: (a). Both sessions recommend it. Consequences:
    - nothing waits for a person, so an unattended loop's work can be
      submitted whole;
    - spec 170 section 3.3 gains a condition, carried by draft 184: a
      delegated decision on a registration without `base` counts as none.
      Until it is in force no delegated decision may be counted, or an
      attempt could be read as the author of its base;
    - a delegated revision must always name its `base`. A host gains nothing
      by leaving it out, since decisions then count as none.

    The cost of (b): the attempt's outcome is a record on the base and holds
    the author's session. Without it a delegated decision counts as none
    (`no-authoring-record`, `independence` in
    `crates/statecraft-envelope/src/admission.rs`). So where nobody signs in,
    an unattended loop's delegated decisions do not count until somebody
    does, once for each new base. The cell cannot enforce (b) either, since
    it holds no Git objects and cannot tell a base from a candidate.

    **If the owner chooses (b), these change:**
    - section 3.7, "A base": the person's sign-in registers it, with no
      chain, no `branch` and so no `via`; with no sign-in and no kept id its
      records stay local as `base-not-registered`, while the attempt's
      revision is still registered and submitted, and the next signed-in
      `hosted submit-records` sends them;
    - R-7's and V-1's clauses on a base say the same;
    - section 3.13, the 123 line: a base that cannot be registered holds back
      its own groups only, where 123 section 3.6 rule 2 ends the invocation;
    - item 10: a person who logged out signs in again for each new base;
    - draft 184 section 3.5, its R-4 and its open item 3 go.

    The request for a base has no `base` member today: the client adds the
    member only when it has one (`crates/statecraft-hosted/src/api.rs`,
    `register_revision`). The cell reads a missing member and a `null` alike
    and always writes `base: null` in the fact
    (`crates/statecraft-review/src/registration.rs:156-159` at the platform's
    `0ecb4859`), so a reader of the fact tests for `null`.
    An attempt's records cannot go with the revision it produced instead: the
    cell refuses an intent whose declared commit is not its base
    (`crates/statecraft-evidence/src/run_record.rs:330-338`).

## Verification

Each line is one command. The implementation writes the tests, against a
fake cell and a local bare repository. The platform writes the shared
vector (one mint, its answer and one renewal, from test-only keys), and its
bytes are copied here unchanged.

```verify:cli
cargo test -p statecraft-run --locked --test delegated_run delegated_attempt_
cargo test -p statecraft-run --locked --test delegated_run run_spec_
cargo test -p statecraft-hosted --locked --test execution_blocks
cargo test -p statecraft-cli --locked --test delegated_run hub_required_
cargo test -p statecraft-cli --locked --test delegated_run branch_outside_prefix_
cargo test -p statecraft-cli --locked --test delegated_run chainless_run_
cargo test -p statecraft-cli --locked --test delegated_run expiry_and_revocation_
cargo test -p statecraft-cli --locked --test delegated_run run_spec_
cargo test -p statecraft-loop --locked --test delegated_loop delegated_loop_
```
