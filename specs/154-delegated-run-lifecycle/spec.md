---
id: "154-delegated-run-lifecycle"
title: "A delegated run's attempts each run under a cell-signed Execution block and need the hub, and a run with no delegation stays the local run it is today"
status: approved
implementation: in-progress
created: "2026-12-12"
summary: >
  The platform's design 12 (agent delegation) runs agent work under a chain
  of two blocks the cell signs. This spec is this product's half of the
  second one, the Execution block, written to say the same as the
  platform's spec 028. Before each attempt of a delegated run, `run` asks
  the cell to mint that attempt's block; it renews the block while it needs
  it, and stops when the delegation is revoked or its Root ends. A
  delegated run has a unique run id, so the spec a run is for is recorded
  and no longer read from the id. A run with no delegation stays the local
  run it is today and needs no hub. Delivery under a delegation waits for a
  platform spec that is not written. An earlier attempt is never
  renewed once a later one exists, by the owner's decision.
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
extends:
  # What an intent records of a run's spec, and who reads it.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The client of the two routes that give a host a block.
  - { spec: "038-hosted-client", unit: { kind: directory, path: "crates/statecraft-hosted/" }, nature: additive }
  # The run path and the verbs that name a run's spec.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  # What a delegation changes in the loop's stops and its pick.
  - { spec: "083-loop-driver", unit: { kind: directory, path: "crates/statecraft-loop/" }, nature: additive }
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
    text: "An Execution block serves one attempt only: a retry, continuation or rework is a new attempt of the same run and gets a new block; a renewal request names the delegation, the repository, the run and the attempt, and nothing else, and yields a block for that same attempt; no attempt is renewed once a later attempt of the run is recorded."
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
    text: "A delegated run's submissions present the attempt's chain, signed by the host key and with no bearer, so the cell records via; a delegated registration and a delegated intake each name `spec`, the block's, at the top level of the registration body and of the `submission` JSON; a delegated registration names `branch`, the branch the attempt's work is delivered on, under the Execution block's `branchPrefix`; the product sends none without these members; a registration presents the chain of the attempt that made the revision, and always names `base`; an attempt's base is registered under that attempt's chain with no `base` member, which names no author, and the attempt's own records go to it only once the attempt's revision is registered, and each evidence submission holds the records of one attempt and presents that attempt's chain; the product never writes via, and records locally the chain digest via will carry."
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
  - id: "R-13"
    kind: requirement
    text: "Before each delegated registration the product compares the commit with the run's own local records: a revision is the commit that the outcome of the attempt whose chain is presented records as its committed candidate, sent with `base` equal to that candidate's recorded parent; a base is that attempt's recorded base commit, sent with no `base`; any other commit is refused `not-this-attempts-commit`, exit 2, with no request made; a commit `land open` makes (delivered, redelivered or completion) is never registered."
    # Section 3.7 states two obligations, R-7 and this one.
    anchor: "3-7-submissions-carry-via"
  - id: "V-1"
    kind: verification
    text: "Against a fake cell that replays the platform's shared vector: the first mint of a delegation on this host carries the bearer and no chain_digest, and a later mint and a renewal carry no bearer; each attempt records its own block; a mint whose answer was lost is repeated with equal members, and a later launch takes the next number; an unreachable cell refuses hub-required with no attempt recorded and nothing prepared for a new run left behind; a block naming another host, a push outside the prefix and a registration naming no branch are refused; every delegated registration and intake carries the block's spec; records of two attempts on one base go in two submissions, each under its own attempt's chain; with no sign-in an attempt's base is registered under its chain with no `base` member in the request, its revision with one, and a receipt that names no base is sent with the attempt's recorded base; an attempt's own records are held as `candidate-not-registered` until its revision is registered, and then sent; a revision once registered is not registered again under a renewed chain; while an earlier attempt's block is still live its own candidate is registered under it with the recorded parent as `base`, also after the workspace and its candidate references are released, and a later attempt's candidate, or a commit no outcome of the run records, is refused `not-this-attempts-commit` with no request made; after a delivery with a completion commit, and after a later attempt's redelivery, each attempt's delivery records are submitted against that attempt's own candidate and no commit `land open` made is registered; once a later attempt is recorded no renewal of an earlier one is sent, and after the earlier one's lease its revision is refused `delegation-scope` with no request made; `delegation-expired` leads to one renewal naming delegation, repository, run and attempt, and `delegation-revoked`, in a `403` or a `404`, to a stop with no further request; `delegation-lease-held` stops the loop `waiting`; two runs of one spec have different ids and every reader of section 3.11 names the one spec; no token, bearer or account label appears in any output, request body or record sent; a chainless run keeps its id, requests no block or token and submits no chain."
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
| Root | After the person confirms a `delegation.grant` act | Tenant, the person's `sub` and generation, the role relied on, the repositories and specs in reach, the closed list of operations, a delegation id, `notAfter` (a week at most for the grant this spec uses) |
| Execution | Once per attempt, when a host asks, and again at each renewal | The Root's digest, one repository, one spec, one run and attempt, a branch prefix, the host (spec 127 host id and key), the provider, an opaque account reference, the operations the attempt needs, the lease (at most 4 hours, never past the Root) |

The platform's spec 028 says how the cell signs an Execution block; this is
the host's half. The owner directed on 2026-12-22 (item 32 of that day's
decisions) that the two are drafted together. The platform's half is a
spec of its own, with its own approval.

**A grant for acts is not used here.** The platform's spec 018 also has a
grant under which a machine only decides. Spec 028 signs no block for it and
answers `delegation-scope`, so a run started under one is refused with that
word and nothing is launched (section 3.3). A later spec may add it.

**How to read section 3.** Its choices are in section 5: item 14 is the
owner's; the others are agents' choices, which only the owner's act that
approves this spec settles. "Section 5 item N" is a row of that section's table of 2026-12-23.

A delegated run exists against a fake cell only until the platform lifts its
own block. Platform spec 026, approved, holds the conditions, and the
constant is `DELEGATION_ADMITTED`; until a change lifts it every delegated
request is answered `delegation-not-admitted`.

## 2. Territory

This spec establishes no file. The implementing change extends
`crates/statecraft-run/`, `crates/statecraft-loop/`,
`crates/statecraft-land/`, `crates/statecraft-hosted/` and
`crates/statecraft-cli/`, and declares those edges itself; this text carries
none.

## 3. Behavior

### 3.1 A delegated attempt

A run is **delegated** when it is started under a Root the person holds
(section 5 item 1); otherwise it is chainless (section 3.8). Which it is, is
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

**The host key is then the standing credential.** After the first mint,
whoever holds this host's signing key can mint, renew and submit under that
delegation with no sign-in. Two things end that: the Root's `notAfter`, a
week at most, and a revocation, which a person can make from a phone and
which takes effect at the next mint, renewal or submission.

**The answer.** `201` or `200` with `{"chain": "<value>"}`. The product
reads the block from it and refuses one that does not name this host's id
and current key, or whose repository, spec, run, attempt, provider, account
reference or operations differ from what it sent: `execution-block-mismatch`,
exit 2, before the intent. This check is advisory, as design 12 makes every
verification on a host, and never replaces the cell's.

**The header's length.** The platform allows at most 7,680 bytes for the
whole `Statecraft-Delegation-Chain` line, name and line end included,
refused both when the grant is requested and at any request that presents it
(its B-9). The mint carries no chain, so a run could do
its work and then fail to register it. The product therefore measures the
line when it reads the mint's answer, refuses a longer one
`execution-block-mismatch`, and never sends one. The number rests on nginx's
documented default of 8 KiB a line, which no request has tested yet. It
follows the platform's text if that changes.

**The record.** The attempt's intent (spec 003 section 3.3) gains `spec`
(section 3.11) and `delegation`: the delegation id, the chain's digest and
the block's members. A renewal is recorded as evidence of the attempt with
the new digest and lease. The chain's bytes stay beside the attempt's launch
records and never enter the chain of records.

**A lost answer.** Before it sends a mint the product keeps the request's
members in the product home, outside the directories a launch creates. It
repeats a mint whose answer was lost once, with equal members, a new nonce
and a new signature; the cell answers an equal repeat with the stored block.

**A number minted but never launched** is left behind (section 5 item 13).
The next launch places its account afresh and takes the number after the
highest one the run has recorded or sent. The cell needs only a higher
number, so it accepts the gap. The local record then has one too, so the
four places that number an attempt by counting (`session.rs:645` and
`attempt.rs:196` in `statecraft-run/src/`, `launch.rs:608` and
`dry_run.rs:590` in `statecraft-cli/src/`) take the highest number instead.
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
record; the old chain is not presented. It renews after a lapse, never past
the Root and never once a later attempt is recorded. A Root is renewed only
by a new `delegation.grant` act.

**When.** The verb that submits asks for a renewal when the attempt's lease
has ended, since no supervisor runs then. The supervisor renews while the
attempt runs, once half of the time from the block's `issuedAt` to its
`notAfter` has passed. An attempt's budget may be a day
(`MAX_BUDGET_SECONDS`) and a lease is 4 hours at most, so a long attempt
renews more than once. A renewal sent earlier returns the current block and
does no harm. While the host's key is the same, a block that already ends
with the Root also comes back unchanged, and the product then asks no more.
After a key change the cell signs a new block there too.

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
`execution-request-invalid` are words of the platform's spec 028.

### 3.4 The GitHub token

**Nothing mints these tokens today.** No platform route exists or is drafted.
Platform specs 017 section 4, 026 section 3.4 and 028 section 4 all leave
them to the GitHub projection's own spec, which is not written. R-4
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
  attempt's work is delivered on (a candidate is on none), which starts with the block's `branchPrefix`. The cell
  refuses one naming no branch, or another branch, `delegation-scope` with
  nothing written, and otherwise records it in `via.branch` as claimed
  (platform 019 B-5). The product sends no delegated registration without
  it.
- **The spec.** Every delegated registration and intake carries `spec`, the
  spec id of the block, spelled as at the mint: at the top level of the
  registration's JSON body, beside `commit`, and at the top level of the
  intake's `submission` JSON, beside `repository` and `revision`, never
  inside `manifest`. The cell compares it with the block and answers
  `delegation-scope` when it is absent or another (platform 017, amended
  2026-12-24). A direct submission sends none.
- **Which chain, a revision.** A revision is registered under the chain of
  the attempt that made it, since spec 170 reads the author from it. When
  that attempt's lease has ended the product renews it first. A revision
  whose attempt has lapsed and been followed can no longer be registered as
  delegated: the product refuses it `delegation-scope` and sends nothing
  (section 5, item 14). The request always names `base`, the attempt's recorded
  base commit, even where a receipt names none; a commit equal to the
  attempt's base is registered as a base. The product registers a commit
  once and keeps the `RevisionId`: `via` is part of the id and holds the
  chain's digest, so registering again under a renewed chain would make a
  second revision.
- **Checked before it is sent.** A block that is still running outlives the
  start of a later attempt, by 4 hours at most, and may still register its
  own attempt's work. So before each delegated registration the product reads
  the run's records. A revision must be the commit that the outcome of the
  attempt whose chain is presented records as its `committed` candidate (spec
  084 section 3.6), and its `base` is the `parent` recorded there. A base
  must be that attempt's recorded base commit, and is sent with no `base`.
  Anything else is refused `not-this-attempts-commit`, exit 2, and no request
  is made. This settles when the work was made without comparing times: the
  supervisor records the candidate when its attempt ends, before another can
  start, and the commit's message names the run and the attempt, so no two
  attempts share one. The candidate reference is not asked for, because
  releasing the workspace deletes it (spec 090) and work registered after
  that is still honest.
- **What the check was compared with.** Read at `85afb43a`, not run: two
  verbs register a revision, and neither can name another commit for honest
  work. `hosted submit` takes the receipt's candidate, which acceptance took
  from the attempt's outcome (spec 084 section 3.7). `hosted submit-records`
  takes the candidate a record names, else the attempt's base (spec 123
  section 3.5); acceptance, verdict, decision and delivery records each stand
  under the attempt whose candidate they name. Every completed attempt that
  `run` launches records a candidate, and one without a committed candidate
  gets no receipt.
- **Commits `land open` makes are never registered,** in a delegated run or
  any other: the delivered commit (spec 082 section 3.9), a redelivery's
  commit (spec 087 section 3.5) and the completion commit (spec 085 section
  3.4). Spec 038 section 3.5 rule 1 registers only a commit with a receipt,
  and these have none. The delivery's `commit` effect records them as facts:
  `commit`, `parent`, `head` and `completion.commit`, under the attempt that
  was delivered. Its `candidate` member stays that attempt's candidate, and
  that is the revision the delivery records are submitted against. After a
  redelivery to the branch first delivered, the later attempt's records name
  the later attempt's candidate in the same way.
- **What nobody checks.** The check above is the product's, on the host's own
  records. A host that skips it, or writes false records, is not stopped, and
  the cell cannot tell: it holds no Git objects and does not know an
  attempt's base from its work.
  - *Under an earlier attempt's block,* until it ends, 4 hours at most after
    the later attempt starts and never past the Root, such a host can
    register work made later, and submit records and make hub calls, as that
    earlier attempt. `via` then names the wrong attempt, provider and
    account, and spec 170 reads the wrong author.
  - *With any live block* it can leave `base` out of a revision, or name a
    wrong one. Left out, the registration names no author, and under spec
    184 a delegated decision on it counts as none. A wrong one is recorded as
    sent. A candidate's only parent is its base, so whoever holds the
    repository can see it, but no reader is required to look.

  Neither gives it another repository, spec or branch prefix than the block
  names, and no registration is a decision (platform 017 B-5).
- **Which chain, evidence.** A submission holds the records of one attempt
  and presents that attempt's chain (section 5 item 15). Today
  `hosted submit-records` groups records by the revision they name and not
  by attempt, so two attempts on one base share a group
  (`record_submission.rs`, `plan`). A delegated run's groups are therefore
  split by attempt as well, and a revision shared by two of them is
  registered once. The segment lists the hashes and marks of the whole
  range, whatever attempt each is from, and stays in the last submission,
  under that submission's chain. It makes no attempt's record another's.
- **A base** (section 5 item 16). An attempt's own records, its intent first,
  are submitted against its base, a commit it did not make. The attempt
  registers its base under its own chain, with its branch, on which the base
  is an ancestor, and with no `base` member. A registration with no `base`
  names no author: its `via` says who submitted the commit, not who wrote
  it. Spec 184 section 3.5 gives spec 170 that reading, and until it is built
  no delegated decision may be counted, or an attempt could be read as
  the author of its base. Later attempts on the same base use the kept id.
  No sign-in is needed. The cell writes `base: null` in the fact for a
  missing member, so a reader tests for `null`.
- **The revision first.** A decision bundle starts at the revision's own
  registration and carries nothing earlier, and spec 170 section 3.4 reads
  the author's session from the attempt's outcome, which is on the base. So
  an attempt's own records are sent only after its revision is registered.
  Until then they stay local, withheld as `candidate-not-registered`. They
  are sent without one only when the attempt can have none, because it did
  not complete. A later attempt does not release them, since the earlier
  one's revision may still be registered while its lease lasts. Records still
  held when that revision can no longer be registered as delegated, or when
  the Root ends or is revoked, go by the person's own sign-in, as a chainless
  run's do.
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
   `interrupted`, with the word as the reason (section 5 items 6 and 8).
   Nothing is delivered, and partial work stays local as spec 003 keeps it.
5. **A run ends when its Root ends.** No later attempt of it can be minted,
   under any delegation. Its record stays, and a new grant starts a new run
   from the current base (section 5 item 12). Recording how an already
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
a revision. Read at `6192adf8`; paths are under `crates/`:

| Reader | What it assumes | What must change |
|---|---|---|
| `statecraft-run/src/spec_return.rs:67`, `:79` | `spec_of`, `spec_of_run`: the id less a recorded return id, else the id | read the recorded `spec` first |
| `statecraft-cli/src/launch.rs:623` | derives the spec from the id before the intent exists | the launch plan carries the spec |
| `statecraft-cli/src/application.rs:1110`, `:1119` | the run id is the spec id or the revision's name | choose or look up a delegated run's id |
| `statecraft-cli/src/application.rs:889` | an id that is not its spec's id is a revision, so not reworkable | test `detail.revise` |
| `statecraft-cli/src/application.rs:900` | `--rework` needs the run id equal to the spec id | compare the run's recorded spec |
| `statecraft-cli/src/application.rs:1446` | `attempt.retry` passes the run id as the spec to run | pass the run's spec, and the run to append to |
| `statecraft-cli/src/completion.rs:168` | the completion commit edits `specs/<run id>/spec.md`, refreshes and names it | use the run's spec for all three; keep the run id for the exchange directory |
| `statecraft-cli/src/delivery.rs:166` | the pull request's `Statecraft-Spec` line prints the run id | print the run's spec |
| `statecraft-cli/src/delivery.rs:412` | an id that is not its spec's id is titled as a revision | test `detail.revise` |
| `statecraft-cli/src/loop_run.rs:530`, `:537`, `:543` | `--spec` filters on run ids, other ids are skipped as revisions, and the spec is the run id | filter on and report the run's spec; test `detail.revise` |
| `statecraft-cli/src/loop_run.rs:577` | a spec's latest run is the run with its id | the last run recording that spec (section 3.12) |
| `statecraft-cli/src/dry_run.rs:589`, `:596`, `:659` | the run id is the spec id | report the id as section 3.1 says |
| `statecraft-run/src/spec_return.rs:643`, `:746` | a revision's run has the name built from its return | find it by its recorded return |

These already ask `spec_of_run` and need no change of their own:
`judging.rs:505`, `trajectory.rs:252`, `completion.rs:57`, `delivery.rs:411`,
`attestation.rs:283`, `application.rs:327` and `session_events.rs:186`, all in
`statecraft-cli/src/`.
The trace projection and the outcome report read the spec from the intent's
contract and the outcome's `specId`. The run id stays only a name for
workspaces, references and record directories, and the new form is valid in
each.

### 3.12 The loop under a delegation

1. **Which runs.** `loop run` under a delegation passes it to each `run` it
   starts. A spec's latest run is then the latest one of that delegation;
   with none it starts one. Delivered runs are still carried to their end
   first (spec 083 section 3.4), whichever kind they are. Another run of the
   spec that has not ended is section 5 item 9.
2. **Waiting.** `delegation-lease-held` and `rate-limited` stop the loop
   `waiting` with that word as the reason, exit 1. It does not sleep, and
   it does not take the next spec. A caller that invokes it again waits at
   least 5 minutes. The cell never says how long the lease has left.
3. **A person is needed.** `delegation-host-unbound`, `delegation-revoked`
   and `delegation-expired` from a renewal stop it `operator-required` with
   that word.
4. **Arming.** The loop stops `operator-required`, `land-arm-delegated`,
   where a chainless loop would call `land arm` (section 5 item 4).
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
  `candidate-not-registered` joins the local reasons. Section 3.7's check
  comes before section 3.6 rule 2, and before 038 section 3.5 rule 3.
- **135** section 3.4: a delegated revision's run id is section 3.11's.

No acceptance command is replaced, so there is no `amends_verification`.

## 4. Out of scope

- The platform's side of both routes, its run record, bounds, retention and
  the lease between hosts (platform spec 028), and a block for a grant for
  acts.
- The cell placing waiting attempts on hosts with headroom, and the headroom
  signal; provider terms.
- The route that mints a GitHub token, and a GitHub ruleset for the prefix.
- What a bound host sends outside a delegation (draft 149).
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

**2026-12-22: the delegation words on a registration are read here.** Draft
155 R-4 asked for them, but only a delegated run of this spec sends such a
request, so 155 could not have been completed alone. R-10 carries it.

**2026-12-23 (agents' choices, not an owner decision): drafted answers to
fourteen items of section 6.** Each takes the recommendation this draft
carried. No owner act is claimed: every answer is a draft's, and the owner
decides them all by ratifying this spec or changing it. Item 14 is
the owner's own entry below. Item 7 was settled before, by platform 017 section
3.2: delivery after the lease needs a new block and a new token.

| Item | Settled | What it costs |
|---|---|---|
| 1 | A run is started under a Root by `--delegation <id>` on `run` and `loop run`, never by a committed setting | without the flag a run is chainless |
| 2 | The run id is section 3.11's, one id at the cell and in the local chain | thirteen readers change |
| 3 | The cell sets the branch prefix, `statecraft/<run>/` | none found |
| 4 | In a delegated run the loop stops where it would call `land arm`, and asks a person | a delegated loop never merges alone |
| 5 | The candidate's author stays the operator until the GitHub projection names the Agent App's bot; spec 082 is then amended | a delegated commit names the operator as its author until then |
| 6 | Renew from half the lease; at a lapse without a block the attempt ends `interrupted` | a cell unreachable for half a lease ends the attempt |
| 8 | An attempt in flight at a revocation ends `interrupted` at the next refused request, and nothing is delivered | it runs on until then, at most half a lease |
| 9 | `run <spec-id> --delegation <id>` adds an attempt to that delegation's latest run of the spec, and starts a run when there is none or its pull request has ended. A loop that finds another run of the spec not ended, chainless or of another delegation, stops `operator-required`, `other-run-open`, unless that run's Root has ended | the loop needs a person there |
| 10 | The bearer once per delegation and host, then the host key alone; section 3.1 says what that key then is and what ends it | the login's refresh token stays until `hosted logout` (draft 149 section 4); a person may log out after the first mint |
| 11 | A loop stops `waiting` when another host holds the spec | whatever starts it again decides how long to wait |
| 12 | A run ends with its Root | work not delivered within the week starts again under a new grant |
| 13 | A number minted and never launched is left behind | gaps in the numbers; its block holds other hosts off the spec until its lease lapses |
| 15 | One evidence submission per attempt, each under its own chain | more requests; an earlier attempt's records are lost to the delegated record once its revision can no longer be registered |
| 16 | An attempt registers its base under its own chain with no `base` member, which names no author | spec 170 gains a condition, by draft 184; every delegated revision must name its `base` |

**2026-12-23 (record, not an owner act): two points the platform's draft 028
found unchecked.** The host now checks a commit and its `base` against its own
records before it registers them (R-13). What a dishonest host can still do is
stated in section 3.7, with its bound. The commits `land open` makes are never
registered, so the check does not meet them.

**2026-12-23 (owner's decision, item 128, "154: keep 14 strict"): an earlier
attempt's block is never renewed.** Former section 6 item 14 (platform O-13),
whether an earlier attempt may be renewed to submit its finished work. It may
not: each attempt's revision is registered before the next attempt is minted,
or while its own lease still lasts, or never as delegated. Not chosen: a
renewal for submission only, with the attempt's last commit fixed at the next
mint. Cost: work finished and not registered in time goes by the person's own
sign-in.

**2026-12-31 (record, not an owner act): the text follows what changed since.**
The platform's spec 028 now leaves a grant for acts out, so section 1 says that
none is used here. Section 3.2 says that a key change gives a new block. The
platform's points once cited as open are settled there. This spec does not depend
on draft 149: it uses the host key of spec 127, the signature of spec 150 and the
sign-in of spec 038, and none of 149's rules.

**2026-12-31: built first, the spec a run is for (section 3.11).** The readers of
section 3.11's table and the four places that number an attempt are changed. Two
choices of the build:

- A later attempt of a run whose record has a `spec` member records it again.
- A retry of a revision is refused as before. It names no unit of work.

**2026-12-31: built second, the client of the two routes (sections 3.1 to 3.3).**
It is tested against the platform's vector, copied from statecrafting/statecraft
at `2a9c9373`. Three choices of the build:

- A listed word counts under any `4xx`. Under a `5xx` the answer is
  `hub-required`, whatever it says.
- A mint counts as lost when no answer arrived whole. An answer that arrived and
  cannot be read is not sent again.
- Operations are compared as a set; the cell may list them in another order.

**2027-01-01: built third, a run started under a delegation (sections 3.1, 3.3 and
3.11).** `run --delegation <id>` chooses the run, asks for the block once the
boundary is admitted, and records it in the intent. `land open` refuses such a run
`github-token-unavailable`. Choices of the build:

- What was sent and what came back is kept in `executions/blocks.jsonl` of the
  product home. When it is there and does not read,
  nothing is sent.
- The attempt asks for two operations, `evidence.submit` and
  `repository.revision.register`: what section 3.7 submits.
- Four refusals are this host's own and come before anything is sent:
  `no-hosted-declaration`, read at the attempt's base; `host-key-unusable`, also
  where there is no key; `request-not-sent`; and a delegation's id of another form,
  which is usage. A file the product cannot keep or read is a failure, exit 4.
- A dry run reports `<spec-id>.<assigned>` for a run it would start, and the id of
  one it would join.

Not built: section 3.4's refusal of `land arm`. That verb takes a pull request and
names no run, and no verb of this product opens one for a delegated run while
`land open` refuses it.

**2027-01-01: built fourth, the lease while an attempt runs (sections 3.2 and
3.10).** Choices of the build:

- The request is sent from a thread of its own, so a slow cell holds up neither an
  operator's stop nor the budget.
- Asked again after a minute: a renewal with no answer this reader knows, and one
  this host could not sign. Every other word ends the asking, `rate-limited`
  included, and the attempt runs to the end of its lease.
- The Root's end is read from the chain. A block that comes back unchanged before
  that end was asked for too early by the cell's clock, and is asked for again.
  Where the Root does not read, an unchanged block is taken for the last.
- The outcome records `delegation`: each renewal's digest and times, and the word
  that ended the attempt. Each renewed chain has a file of its own beside the first.
- The host's key is not compared while an attempt runs, since nothing is signed
  under the chain then. The verbs that submit compare it.

**2027-01-01: built fifth, the branch check and `hosted submit` (sections 3.6, 3.7
and 3.10).** Choices of the build:

- `land open` checks the branch before it refuses `github-token-unavailable`, so the
  check holds from now on and not only once a token can be had.
- The cell and the repository are those declared at the attempt's base. Where the
  project now names others, or `--cell` does, the verb refuses `delegation-scope`: a
  signed request goes to no other cell.
- A run whose id has section 3.11's form and whose delegation this host cannot read
  is refused, `chain-unreadable` or `delegation-invalid`. It is never sent by the
  person's sign-in because something did not read.
- Each `RevisionId` is kept in `executions/revisions.jsonl` of the product home, by
  cell, repository, commit and base, and one verb at a time looks there and registers;
  another is refused `submission-in-progress`. If the answer to a registration is
  lost and the chain is renewed before the next try, the cell makes a second revision.
- `--plan` says whether the chain is renewed first and which id is kept, and refuses
  what the verb would refuse before it sends anything.
- A renewal a verb asks for is kept as the next chain's file beside the attempt's
  launch records, and the submission's own local record names the digest presented.
  It adds no line to the run's record, as spec 123 section 3.8 has for
  `hosted submit-records`.
- A revision refused `delegation-scope` has no other way through `hosted submit`.
  `submit-records` sends it with the attempt's records by the person's own sign-in.

**2027-01-01: built sixth, `hosted submit-records` for a delegated run (sections 3.7
and 3.10).** Choices of the build:

- Without `--run` a delegated run's records are withheld as `delegated-run`.
- An attempt that has not ended may still have a revision, so its own records wait.
- The cell's word that a delegation is over stops the verb and is kept in
  `executions/ended.jsonl` of the product home; for a renewal refused
  `delegation-scope` it is kept for that attempt. The next invocation sends what is
  left by the person's sign-in, and a revision registered before keeps its id.

**2027-01-01: built seventh, the loop (section 3.12).** Choices of the build:

- Section 5 item 9 holds for a chainless loop too: an open delegated run of the spec
  stops it. Only a Root's end excepts a run, not a revocation.
- A delivered run of another kind is carried to its end, but a rework of it stops the
  loop `other-run-open`. A person arms every delegated run, in either loop.
- `delegation-expired` at a mint stops it as from a renewal. Any other word that ended
  an attempt is the detail of `attempt-not-completed`.
- A lease that only lapsed is that detail too: a person's `run` goes on under the
  delegation.
- A chainless loop still stops `still-ready` or `closed` where the spec's latest run
  is a delegated one that ended so. A loop under a delegation with no run of its own
  starts one, as section 3.12 item 1 says.

**2027-01-01: built eighth, submissions over the cell's limit (section 3.7).** Under a
chain the cell reads 1 MiB of a request, so `submit-records` splits a larger one
between records. Sent again after a failure, the last part differs, and seldom another;
the cell keeps one attestation of a record (spec 123 section 3.6 rule 4).

- The segment goes last, where need be with one small record alone. Where none of the
  run's records fits beside it, the verb refuses `body-too-large`.
- A record that fits in no request is withheld as `body-too-large`, exit 1. It goes
  by the person's sign-in once the chain is over.

**2027-01-01: a renewal reads a listed word under `503` too (R-10).** The choice of
2026-12-31 to read none under a `5xx` did not meet R-10 for a renewal. A mint keeps
it: section 3.3's table gives every `503` at a mint as `hub-required`.

## 6. Open for the owner

Nothing. The numbers of former items are kept so that references hold.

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
cargo test -p statecraft-cli --locked --test delegated_run via_
cargo test -p statecraft-cli --locked --test delegated_run delegated_loop_
cargo test -p statecraft-loop --locked --test delegated_loop delegated_loop_
```
