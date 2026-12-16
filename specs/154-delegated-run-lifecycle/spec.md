---
id: "154-delegated-run-lifecycle"
title: "A delegated run's attempts each run under a cell-signed Execution block and need the hub, and a run with no delegation stays the local run it is today"
status: draft
implementation: pending
created: "2026-12-12"
summary: >
  Amends specs 083 and 003 as the platform's design 12 (agent delegation),
  adopted 2026-12-11, statecrafting/statecraft #160 (894672d), requires: a
  delegated run's attempts each run under a cell-signed Execution block
  inside a Root, need the hub, deliver with installation tokens renewed
  within a lease under the block's branch prefix, carry no commit trailer,
  and submit so that the cell records via. A run with no delegation stays valid locally,
  cannot submit as delegated and gets no GitHub token; starting a run inside
  a Root is not run.dispatch. Nothing is built before ratification, and no
  delegated submission is admitted until G-09's later contract is ratified.
amends:
  - "003-work-and-run-semantics"
  - "083-loop-driver"
depends_on:
  - "003-work-and-run-semantics"
  - "038-hosted-client"
  - "050-local-halt"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "084-the-run-commits-the-candidate"
  - "121-host-mode-and-hub-login"
  - "127-host-signing-key"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Before each attempt of a run started under a Root is launched, run obtains from the cell an Execution block for that run and attempt on this host and records the delegation id, the chain digest and the block's members in the attempt's intent; a block that does not name this host, repository, spec, run and attempt refuses the attempt before its intent."
    anchor: "3-1-a-delegated-attempt"
  - id: "R-2"
    kind: requirement
    text: "An Execution block serves one attempt only: a retry, continuation or rework gets a new block, and a renewal request names only the attempt and yields a new block for that same attempt."
    anchor: "3-2-one-block-per-attempt"
  - id: "R-3"
    kind: requirement
    text: "When the cell cannot be reached or refuses the block, a delegated attempt is refused hub-required and nothing is spent; no offline path launches one."
    anchor: "3-3-the-hub-is-required"
  - id: "R-4"
    kind: requirement
    text: "A delegated run's delivery uses only installation tokens the cell mints for the attempt's lease, a token renewed within the lease when it nears its hour; no token reaches an output, a record, a commit or the supervised process, and none is used after the lease."
    anchor: "3-4-the-github-token"
  - id: "R-5"
    kind: requirement
    text: "No commit of a delegated run carries a delegation trailer or names the delegation."
    anchor: "3-5-commits"
  - id: "R-6"
    kind: requirement
    text: "Every push of a delegated run is refused branch-outside-prefix, before any network write, unless the branch lies under the attempt's Execution block's branch prefix."
    anchor: "3-6-the-branch-prefix"
  - id: "R-7"
    kind: requirement
    text: "A delegated run's submissions present the attempt's chain so the cell records via; a delegated registration names `branch`, the branch the revision is on, under the Execution block's `branchPrefix`, and the product sends none without it; the product never writes via, and records locally the chain digest via will carry."
    anchor: "3-7-submissions-carry-via"
  - id: "R-8"
    kind: requirement
    text: "A run with no delegation is valid locally as today: it requests no Execution block and no installation token, submits only as a direct submission, and never becomes delegated."
    anchor: "3-8-the-chainless-local-run"
  - id: "R-9"
    kind: requirement
    text: "A person's run or loop run under their own Root is placement, not run.dispatch: no verb sends or accepts run.dispatch, and spec 050's dispatch scope still stops loop run."
    anchor: "3-9-not-run-dispatch"
  - id: "R-10"
    kind: requirement
    text: "A delegated run tells the cell's `delegation-expired` from `delegation-revoked` by the word, whatever the status: after `delegation-expired` it asks once for a new Execution block naming only the attempt and continues under it if the cell signs one; after `delegation-revoked`, or a refused renewal, it makes no further request under that chain and stops."
    anchor: "3-10-expiry-and-revocation"
  - id: "V-1"
    kind: verification
    text: "Against a fake cell: each attempt records its own block; an unreachable cell refuses hub-required with the chain unchanged; a block naming another host, a push outside the prefix and a registration naming no branch are refused; `delegation-expired` leads to one renewal request naming only the attempt and `delegation-revoked`, in a `403` or a `404`, to a stop with no further request; no token byte appears in any output or record; a chainless run requests no block or token and submits no chain."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/record.rs"
      - "crates/statecraft-loop/src/lib.rs"
      - "crates/statecraft-land/src/lib.rs"
      - "crates/statecraft-cli/src/commands.rs"
---

# 154: A delegated run's lifecycle, and the chainless local run

## 1. Purpose

The platform's design 12 (agent delegation), adopted 2026-12-11,
statecrafting/statecraft #160 (894672d), runs agent work under a human's
delegation: a chain of two blocks, both signed by the platform issuer.

| Block | Signed when | Holds |
|---|---|---|
| Root | After the person confirms a `delegation.grant` act | Tenant, the human's `sub` and generation, the role relied on, the repositories and specs in reach, the closed list of operations, a delegation id, `notAfter` (a week at most) |
| Execution | Once per attempt, when the cell places the work on a host, and again at each renewal | The Root's digest, one repository, one spec, one run and attempt, a branch prefix, the host (spec 127 host id and key), the provider, an opaque account reference, the operations the attempt needs, the lease (at most 4 hours, never past the Root) |

This spec is the design's amendment of specs 083 and 003, "a delegated
run's lifecycle and the chainless local run".

Nothing here is built before the owner ratifies it, and no cell admits a
delegated submission until the design's acceptance contract (G-09's later
contract) is ratified; until then a delegated run exists against a fake cell
only. The `host.request` domain and the commit-signing key are the amendment
of spec 127, and a host holding no refresh token that of spec 121.

## 2. Territory

This spec establishes no file. The implementing change extends
`crates/statecraft-run/`, `crates/statecraft-loop/`,
`crates/statecraft-land/`, `crates/statecraft-hosted/` and
`crates/statecraft-cli/`, declaring its `extends` edges; a draft declares
none.

## 3. Behavior

### 3.1 A delegated attempt

1. A run is **delegated** when it is started under a Root the person holds;
   otherwise it is chainless (section 3.8). Which it is, is fixed when the
   run starts and recorded in its first record.
2. Before each attempt of a delegated run is launched, `run` asks the cell
   for that attempt's Execution block and receives the chain. The attempt's
   intent (spec 003 section 3.3) records the delegation id, the chain's
   digest and the block's members; the chain's bytes are kept beside the
   attempt's launch records, never in the chain of records.
3. The product refuses a block that does not name this host's enrolled id
   and key (spec 127), the run's repository and spec, and this run and
   attempt. The check is advisory, as the design makes every verification
   on a host, and never substitutes for the cell's.
4. A refusal under rule 2 or 3 precedes the attempt's intent: no attempt is
   spent.

### 3.2 One block per attempt

The design signs a block "once per attempt", and its lease keeps two hosts
off the same work. A block never serves another attempt: a retry, a
continuation (spec 048) and a rework (spec 082) each get a new block. A
renewal names only the attempt and yields a new block for that same
attempt: the cell renews "from the Root and its own run record, never from
anything the host presents", and a lapsed lease needs a new Execution block
(platform 017 section 3.2). A Root is renewed only by a new
`delegation.grant` act, never by a host.

### 3.3 The hub is required

Only the cell signs an Execution block (the design's decision 7). When it
cannot be reached or refuses the block, the attempt is refused
`hub-required`, exit 2, with the cell's reason when given, and nothing is
spent. The chainless run is the only offline path; spec 083 section 4's
"The hub and the phone" no longer excludes the hub from a delegated run.

### 3.4 The GitHub token

The cell mints GitHub App installation tokens for the attempt's lease,
each narrowed to the one repository and to contents and pull-request
permissions and valid at most an hour. A lease runs up to 4 hours, so a
long attempt renews the token within the lease, not the lease (platform 017
O-8). These tokens are the only GitHub credential a delegated run's
delivery uses: `land open` pushes and opens its pull request with them,
not with the operator's. Each is held as spec 038 section 3.3 holds a
credential, appears in no output, record, receipt or commit, never enters
the supervised process, and none is used after the lease (that GitHub
honours the last for the rest of its hour is the design's residual).

### 3.5 Commits

No commit of a delegated run carries a `Statecraft-Delegation:` trailer or
names the delegation; the design dropped the trailer for `via`.

### 3.6 The branch prefix

GitHub cannot narrow a token to a branch, so the prefix is "a
Statecraft-side check for now". Every push of a delegated run (today `land
open`'s `statecraft/<run-id>/<attempt>`, spec 082 section 3.9) is refused
`branch-outside-prefix`, exit 2, before any network write, unless the
branch lies under the block's `branchPrefix`.

### 3.7 Submissions carry `via`

A delegated run's submissions (spec 038's registration and evidence, the
Root's closed list) present the attempt's chain, each request signed under
spec 127's amended `host.request` domain. A delegated registration names
`branch`, the branch the revision is on, which starts with the Execution
block's `branchPrefix`; the cell refuses one naming no branch, or another
branch, `delegation-scope` with nothing written, and records it in
`via.branch` as claimed (platform 019 B-5). The product sends no delegated
registration without `branch`. The cell writes `via`; this product never
does, and the chain digest section 3.1 records is the one `via.chain`
carries.

### 3.8 The chainless local run

The design: "A run with no delegation stays valid locally; it cannot submit
as delegated and gets no GitHub token." A run started without a Root is the
run spec 003 describes today and needs no cell. It records no delegation,
requests no Execution block and no installation token, submits (if at all)
directly with no chain, and is never made delegated after it starts.

### 3.9 Not `run.dispatch`

`run.dispatch` is the cell asking a host to start a run, refused
`dispatch-not-admitted`. A person's `run` or `loop run` on their own host
under their own Root is placement, not dispatch, and no verb sends or
accepts `run.dispatch`. Spec 050's local `dispatch` halt scope is unchanged
and still stops `loop run`, delegated or not. No verb records a decision,
an answer or an approval as made under a delegation, and `loop run` stops
`refused` on `hub-required` or `branch-outside-prefix` as on any refusal.

### 3.10 Expiry and revocation

The cell keeps expiry and revocation apart because a host acts differently
on each: it renews after expiry and stops after revocation (platform 017
section 3.2). The product reads the word, never the status: a refusal
answers `403` in the caller's tenant and `404` across tenants with the same
delegation word (017 B-2), and the hosted client hands the word to the run
(spec 155).

1. **`delegation-expired`** (a block's expiry or a lapsed lease): `run`
   asks the cell once for a new Execution block naming only the attempt
   (section 3.2) and continues under it if the cell signs one.
2. **`delegation-revoked`** (the delegation or the Root's human revoked,
   or, with platform 020 B-7, the human's generation changed): `run` makes
   no further request under that chain, requests no renewal, and stops;
   `loop run` stops `refused` with the cell's word.
3. A renewal the cell refuses ends the chain's use as rule 2 does. An
   expired Root cannot be renewed by a host (section 3.2).
4. What happens to an attempt in flight when either word arrives is
   section 6 items 6 and 8 (R-10).

## 4. Out of scope

- The cell placing waiting attempts on hosts with headroom, and the
  headroom signal (the design's own contract); provider terms.
- `host.request`, the replay window and the commit-signing key (spec 127's
  amendment); the host's refresh token (spec 121's).
- The platform's routes for an Execution block and for token minting.
- A GitHub ruleset for the prefix, until its behaviour is verified.

## 5. Resolved decisions

**2026-12-11: section 3's rules are the adopted design's, not reopened
here:** the hub, one block per attempt, a token per lease, no trailer, the
prefix check, the chainless run, and placement is not `run.dispatch`.

**2026-12-16: the lifecycle follows the platform's chain rules.** Platform
017 section 3.2 puts the Root's digest in the Execution block, caps the
lease at 4 hours and never past the Root, renews a block from the Root and
the cell's run record, and keeps `delegation-expired` apart from
`delegation-revoked` so a host renews after one and stops after the other
(R-10, section 3.10); 017 O-8 renews the hour-long installation token
within the lease (R-4, section 3.4); 019 B-5 requires `branch` on a
delegated registration, refused `delegation-scope` when it is missing or
outside the prefix (R-7, section 3.7). 020 B-7, which ends a chain on a
generation change, is cited at statecrafting/statecraft #184 head 5175beb.

## 6. Open for the owner

1. **How a run is started under a Root.** Recommendation: `run --delegation
   <id>`, which `loop run --delegation <id>` passes on, never a committed
   member, since a Root lives a week; consequence: without it, runs are
   chainless.
2. **Whose run id the block names.** Recommendation: the local run's,
   registered with the cell when the run starts; consequence: one id joins
   the cell's record and spec 003's.
3. **Branch name against prefix.** Spec 082 pushes
   `statecraft/<run-id>/<attempt>`; the design's example is `agent/042/r1`.
   Recommendation: the product proposes `statecraft/<run-id>/` and the cell
   signs or refuses it; consequence: spec 082's name is unchanged.
   Platform 019 B-5 fixes only that the registered branch starts with the
   signed `branchPrefix`; who proposes the prefix stays this item.
4. **`land arm` in a delegated run.** The token is fenced from merge
   enqueue, and the gate is the attest check bound to a human act.
   Recommendation: the driver stops `operator-required`,
   `land-arm-delegated`, at `arm`; consequence: spec 083 gains a reason, and
   a delegated loop never reaches `merged` alone.
5. **The candidate's author and signature.** Spec 084 makes an unsigned
   commit by `statecraft <candidate@statecraft.invalid>`; the design wants
   the Agent App's bot and the commit-signing key. Recommendation: amend
   spec 084 separately, after spec 127's amendment; consequence: until then
   a delegated candidate is spec 084's.
6. **A lease that lapses mid-attempt.** Recommendation: the supervisor ends
   the attempt `interrupted`; consequence: a long attempt renews first.
   Platform 017 section 3.2 settles part: a lapsed lease is not revived,
   it needs a new Execution block (section 3.10 rule 1); whether the
   attempt survives the gap stays this item.
7. **Delivery after the lease.** `land open` runs after acceptance and the
   decision, perhaps after the lease lapsed. Recommendation: it renews the
   attempt's lease and receives a fresh token, else `hub-required`;
   consequence: a delegated delivery always needs the hub. Platform 017
   section 3.2 settles that delivery after a lapsed lease needs a new
   Execution block, and with it a token minted for that lease.
8. **An attempt in flight when its delegation is revoked.** The platform
   says the host stops (017 section 3.2), not whether the supervised
   process is ended or only denied further cell requests. Recommendation:
   the supervisor ends the attempt `interrupted` at the next request
   refused `delegation-revoked`, and no delivery follows; consequence: no
   work continues under a withdrawn authority, and the attempt's
   partial output stays local as spec 003 keeps it.

## Verification

Each line is one command; the implementation writes the tests, against a
fake cell and a local bare repository.

```verify:cli
cargo test -p statecraft-run --locked --test delegated_run delegated_attempt_
cargo test -p statecraft-cli --locked --test delegated_run hub_required_
cargo test -p statecraft-cli --locked --test delegated_run branch_outside_prefix_
cargo test -p statecraft-cli --locked --test delegated_run chainless_run_
cargo test -p statecraft-cli --locked --test delegated_run expiry_and_revocation_
cargo test -p statecraft-loop --locked --test delegated_loop delegated_loop_
```
