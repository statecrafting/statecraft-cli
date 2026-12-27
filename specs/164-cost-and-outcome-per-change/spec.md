---
id: "164-cost-and-outcome-per-change"
title: "A read-only report states, per repository, spec, adapter and provider, the cost of each landed change, the rework and acceptance rates, and the tokens spent on attempts that never landed"
status: approved
implementation: complete
created: "2026-12-18"
summary: >
  Amends spec 006. Spec 095's gateway usage and priced cost, spec 082's
  acceptance, decision and delivery records, spec 087's outer results and
  redeliveries and the rework intent are recorded, and nothing folds them.
  This spec adds one read-only verb that folds them into cost per landed
  change, rework rate, acceptance rate and tokens on attempts that never
  landed, by repository, spec, adapter, provider and provider account. An
  API-key account's line is priced cost; a subscription's is utilisation
  and headroom, never a per-token price. It writes no record and feeds no
  decision. It states what is not recorded: no account identity or
  credential type, no gateway usage for judge sessions, no usage on
  witnessed, Codex, pre-095 or reconciled attempts, and no link for a
  change merged outside land open.
amends:
  - "006-command-surface"
extends:
  # The fold: `outcome_report.rs` beside `usage.rs` and `review.rs`.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # `run report`, its binding and its rendering.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "007-family-envelope"
  - "082-judges-and-decision"
  - "083-loop-driver"
  - "087-rework-after-failed-delivery"
  - "095-gateway-usage-and-spend-limits"
  - "114-spend-limits-fail-closed"
obligations:
  - id: "R-1"
    kind: requirement
    text: "run report <path> folds the repository's chain, and run report --all-projects folds the chain of every repository the product home's register names, into the measures of section 3.2 grouped by section 3.1's dimensions; each measure is computed only from the records section 3.4 names, and the answer names the price catalog identity of every cost it sums."
    anchor: "3-1-the-verb-and-its-dimensions"
  - id: "R-2"
    kind: requirement
    text: "A value the records do not hold is reported not-recorded with a count of the attempts or runs it applies to, never zero and never estimated; usage recorded unknown, a missing usage member, a missing provider-account identity and a judge's provider-claimed cost are each counted under their own word and never added to a gateway total."
    anchor: "3-5-what-the-records-do-not-hold"
  - id: "R-3"
    kind: requirement
    text: "An attempt charged to a metered (API-key) account contributes priced cost; one charged to a subscription contributes tokens and attempts to its account's utilisation and headroom and never a cost; one whose credential type is not recorded contributes tokens only; cost per landed change names the accounts it covers and the attempts it leaves out."
    anchor: "3-3-two-kinds-of-account"
  - id: "I-1"
    kind: invariant
    text: "The report writes no record, file or lock in the product home or a target, takes no run lease, reads no network, runs no provider and no Git command that writes, and no verb, policy, limit or decision reads its answer."
    anchor: "3-6-read-only"
  - id: "V-1"
    kind: verification
    text: "Over fixture chains: a run merged by land record, a run held and reworked then merged, a run delivered and closed, a run never accepted, a witnessed attempt, a reconciled attempt, an attempt from before spec 095 and a judge verdict carrying a provider-claimed cost, and attempts of an API-key account, of a subscription and of no recorded credential type each fold to the measures and not-recorded counts section 3 states; two catalogs are summed separately; and the chain, the home and the target are byte-identical after the verb."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/usage.rs"
      - "crates/statecraft-run/src/review.rs"
      - "crates/statecraft-run/src/rework.rs"
      - "crates/statecraft-cli/src/launch.rs"
      - "crates/statecraft-cli/src/judging.rs"
      - "crates/statecraft-loop/src/record.rs"
---

# 164: Cost and outcome per landed change

## 1. Purpose

Each gateway-carried attempt's outcome holds its tokens and a catalog
price (spec 095); specs 082 and 087 record acceptance, decision, delivery,
merge, outer result, rework and redelivery. No verb reads them together,
so what a merged change cost, how often the builder tried again, and what
went on work that never merged are read from the chain by hand. This spec
adds that fold, over records that exist, and names the questions the
records cannot answer today.

## 2. Territory

This spec establishes no file. The implementing change adds the fold to
`crates/statecraft-run/` (spec 003's), beside `usage.rs` and `review.rs`
whose records it reads, and the `run report` binding and its rendering to
`crates/statecraft-cli/` (spec 006's), with tests in both crates, and
declares its `extends` edges; a draft declares none.

## 3. Behavior

### 3.1 The verb and its dimensions

`run report <path>` reads the one chain spec 003 section 3.3 keeps for that
registered repository. `run report --all-projects` reads the chain of every
target the home's `projects.json` names (spec 002), one after another; a
chain that cannot be read is listed with its reason and the others are
still reported. `--since <date>` and `--until <date>` bound the runs by
their first record's time. `--json` answers in the family envelope (spec
007).

Every measure is grouped by four dimensions, each read from one record:

| Dimension | Read from |
|---|---|
| repository | the chain read, named as the register names it |
| spec | the run's spec id, from the attempt outcome's `specId` |
| adapter | `providerSession.adapter` on the attempt's outcome (spec 082 section 3.3) |
| provider | the catalog provider whose `dialect` is the outcome's `usage.dialect` (spec 095 section 3.3, `provider_of` in `crates/statecraft-run/src/usage.rs`) |

A fifth dimension, the provider account with its credential type, is read
as section 3.3 says; today no record holds it (section 3.5, gap 1).

### 3.2 The measures

1. **A landed change** is a run whose latest `delivery` record carries the
   `merged` end `land record` appended (spec 082 section 3.10), with the
   merge commit GitHub reported. A run delivered and still open, or
   `closed`, is not landed.
2. **Cost per landed change** is the sum of `usage.cost.microUsd` over
   every attempt of a landed run charged to a metered account (section
   3.3), rework attempts included, divided by the number of those runs; the
   answer names the accounts it covers and counts the attempts it left out.
   Tokens are reported beside it per class, summed
   from `usage.models`, since tokens are the fact and cost is derived (spec
   095 section 3.3).
3. **Acceptance rate** is the attempts whose acceptance in force reads
   `accepted` (spec 082 section 3.5) over the attempts that have any
   acceptance record. Attempts with an outcome and no acceptance record are
   counted separately as `not-accepted-yet`, and are not in either term.
4. **Rework rate** is the landed or held runs with at least one rework
   attempt, read as an attempt intent carrying `detail.rework` (spec 082
   section 3.8, `INTENT_KEY` in `crates/statecraft-run/src/rework.rs`),
   over all landed or held runs. Redeliveries (spec 087 section 3.5) are
   counted beside it, per run, and `delivery-result` words (spec 087
   section 3.2) are counted by word.
5. **Tokens on attempts that never landed** is the sum of every token class
   over the attempts of runs that are not landed, split by how the run
   stands: `closed`, `open`, `held`, `undecided`, `not-accepted`.

A sum with non-zero `incompleteRequests` or `unreadableRequests` (spec 095
section 3.2) is reported as a lower bound.

Costs recorded under different catalog identities are never added. Each
measure that sums cost is reported once per catalog identity seen, named
`<version>:<digest>` as the record names it. Nothing is re-priced.

### 3.3 Two kinds of account

A provider account is a **subscription** sign-in or a metered **API key**.
The report shows each as what it is:

| Credential type | Its line |
|---|---|
| `api-key` | priced cost from spec 095's catalog, with tokens per class |
| `subscription` | utilisation: tokens per class and attempts inside its quota or rate window, and headroom against that window; never a cost |
| not recorded | tokens and attempts only, counted `credential-type-not-recorded` |

1. A subscription's price is fixed, not per token: no catalog price is
   applied to its tokens, its attempts are left out of cost per landed
   change, and spec 095's recorded `usage.cost` on them is not shown.
2. Headroom needs the window's size and start. Where the account model
   does not state them, headroom is `not-recorded` and utilisation is the
   counts alone.
3. The account, its credential type and its window are owned by the
   provider pool, spec 168 (section 5). This spec reads them as
   that draft records them on an attempt and defines none of them. Until it
   does, every attempt is `credential-type-not-recorded`, so cost per
   landed change covers no account and says so.

### 3.4 The records read

Only these: the attempt outcome's `usage`, `spendLimits` and
`providerSession` (spec 095 sections 3.1 and 3.4, spec 114 section 3.3,
spec 082 section 3.3); the `acceptance`, `review-decision` and `delivery`
records and the rework intent (spec 082 sections 3.5 to 3.10); the
`delivery-result` and redelivery records (spec 087 sections 3.2 and 3.5);
and the `loop` record, which names each iteration's run (spec 083 section
3.9). A loop's cost is the sum of its runs' attempts; `--loop` groups the
measures by loop invocation.

### 3.5 What the records do not hold

Each gap was checked against the specs and the code named. The report
answers each with `not-recorded` and a count (R-2).

1. **No provider account, credential type or window.** The attempt's
   launch record names the credential backend only, `credentialBackend`
   `file` or `helper` (spec 101 section 3.3;
   `crates/statecraft-cli/src/attempt.rs`), and the gateway's endpoint
   (spec 051 section 5, 2026-11-01). The gateway sends the operator's one
   stored token as `Authorization: Bearer` whatever it is
   (`crates/statecraft-home/src/provider_token/gateway.rs`), under the
   variable `CLAUDE_CODE_OAUTH_TOKEN` (`provider_token.rs`), and records no
   word saying whether it is a subscription sign-in or an API key. The
   gateway reads only usage fields (spec 095 section 3.1), never a
   rate-limit header, and quota parking is out of scope (spec 095 section
   4), so no window is recorded. Not found in specs 042, 051, 095, 101 or
   114.
2. **Judge sessions' tokens are not accounted.** Review judges (spec 082
   section 3.3) and question judges (spec 100 section 3.3) launch through
   `crates/statecraft-home/src/judge.rs`, which opens and revokes the
   gateway but never reads its meter. A verdict keeps only `cost`, the
   stream's child-attested `total_cost_usd` (spec 082 section 3.5;
   `crates/statecraft-cli/src/judging.rs`); a question answer keeps no cost
   or token (spec 100 R-4). Claimed costs are summed under
   `provider-claimed`, apart from every gateway total.
3. **No loop-level cost.** The `loop` record (spec 083 section 3.9;
   `crates/statecraft-loop/src/record.rs`) holds steps, runs, the pull
   request, the merge commit and `humanActs`, and no usage or cost. A
   loop's cost is the sum of its runs' attempts (section 3.4), so it
   inherits gaps 2 and 4.
4. **Attempts with no gateway usage.** Witnessed and Codex attempts
   record `usage` `unknown` (spec 095 section 3.5); attempts before 095
   have no `usage`; a reconciled attempt (spec 003 section 3.6.1) has none,
   because only the supervisor's conclusion writes it
   (`crates/statecraft-cli/src/launch.rs`) and
   `crates/statecraft-run/src/reconcile.rs` never names it. Each is counted
   by which it is.
5. **A merged pull request is tied to its run only through `land open`.**
   The `delivery` record and the `Statecraft-Run:` body line (spec 082
   section 3.10) link a run to its pull request and merge commit only when
   this product delivered it and `land record` read it merged. A candidate
   shipped by hand, or a merge `land record` has not read, has no record
   naming it: the first is invisible, the second counts as `open`.
6. **The outer gate's own cost.** The hosted AI review's `delivery-result`
   record holds no token or cost (spec 087 section 3.2). Not found in
   specs 024, 062 or 087.

### 3.6 Read-only

The report folds each chain in memory, up to its last complete record. It
takes no run lease (spec 048), lock or live slot, appends nothing, writes
no file in the home or a target, truncates no torn tail, reads no network
and starts no provider and no Git process that writes. No verb, policy,
spend limit, decision, admission or loop step reads its answer.

### 3.7 Exit codes

0 when every chain read was folded; 1 when at least one chain could not be
read and the others were reported; 2 for a path that is not a registered
repository; 3 for usage; 4 when no chain could be read. As spec 006
section 3.3 fixes.

### 3.8 The amended spec

Spec 006 section 3.1's command tree gains one row: `run report <path>
[--all-projects] [--since <date>] [--until <date>] [--loop]`, owned by
`003`, which folds the run records into section 3.2's measures and reads
only. No acceptance command of spec 006 is replaced, so this spec declares
no `amends_verification`.

## 4. Out of scope

- Recording anything new: an account, a credential type, a window, a
  judge's gateway usage, a loop's cost, or the hosted review's tokens.
- The account and credential-type model, a subscription's window and its
  fixed price: the provider pool's, spec 168 (section 5).
- Re-pricing, a limit across runs, and reading GitHub, the hosted cell or
  a provider's billing API.

## 5. Resolved decisions

**2026-12-18: the owner's direction.** A read-only report, per repository,
spec, adapter and provider account, of cost per landed change, rework rate,
acceptance rate and tokens spent on attempts that never landed, built only
from records that exist today: spec 095's token accounting and priced
catalog with spec 114's fail-closed limits, attempt and acceptance records,
spec 082's land or hold decision and spec 087's rework. What the report
needs and the records do not hold is stated, not estimated. A provider
account is a subscription or an API key: a subscription's line is
utilisation and headroom against its window, never a per-token cost; an
API key's is priced cost; and the account model belongs to the later
provider pool draft, which this spec only reads.

**2026-12-19 (owner's decision): the open items as recommended.** Item 1:
the verb is `run report`, with no new top-level word. Item 2: a landed
change is a run whose delivery `land record` read `merged`. Item 3: a
landed change carries the cost of every attempt of its run, rework
included. Item 4: the account and its credential type are read from the
provider pool (spec 168), this spec built first and reading
`credential-type-not-recorded` until the pool lands; the type is never
derived from the token's shape or from `credentialBackend`. Item 5: a later
spec has the judge launch record the gateway meter's usage, and until then
claimed judge cost is reported apart. Item 6: a later spec has the
supervisor record its meter's running totals before the outcome, and until
then a crashed attempt's spend is `not-recorded`. Item 7: the report shows
only what the records link and reads no GitHub. Item 8: an attempt of no
recorded type shows tokens only. Item 9: the rework rate's denominator is
landed or held runs.

**2026-12-19 (implementation): the choices the text left open.** The fold
is `crates/statecraft-run/src/outcome_report.rs` and the verb
`crates/statecraft-cli/src/run_report.rs`. `run report` takes a path or
`--all-projects`, never both. `--since` and `--until` take `YYYY-MM-DD` and
both are inclusive of the named day. A run stands by its latest
pull-request end (`landed`, `closed`); else `open` when delivered or its
latest attempt's decision in force is `land`; else `held` when any
attempt's decision in force is `hold`, so a held run awaiting its rework
stays held; else `undecided` when its latest attempt is accepted; else
`not-accepted`. Every attempt is grouped by repository, spec, adapter,
provider and account (and loop with `--loop`); a run counts in each group
one of its attempts falls in, and cost per landed change divides each
catalog's sum by the landed runs that contributed to it, rounded up. The
account is read from the intent's `providerAccount` as spec 168 section
3.3 records it; a subscription's headroom is `not-recorded` until a record
states its window. A usage that does not read as spec 095 wrote it is
counted `usage-not-recorded`, and an `unknown` usage is
`usage-unknown-witnessed` when the outcome's witness posture shows a
requested witness, otherwise `usage-unknown`.

## 6. Open for the owner

Each item was closed by the owner on 2026-12-19 (section 5) as its
recommendation read; each is kept as a numbered item so references to it
hold.

1. **The verb.** Closed: `run report`.
2. **What a landed change is.** Closed: a run whose `land record` read
   `merged`.
3. **Whose cost a landed change carries.** Closed: every attempt of the run.
4. **The account and its credential type (gap 1).** Closed: read from the
   provider pool, `credential-type-not-recorded` until it lands.
5. **Judge sessions' tokens (gap 2).** Closed: a later spec records them;
   claimed cost reported apart until then.
6. **Usage lost to reconciliation (gap 4).** Closed: a later spec records
   running totals; `not-recorded` until then.
7. **Changes merged by hand (gap 5).** Closed: only what the records link.
8. **An attempt of no recorded type.** Closed: tokens only.
9. **The rework rate's denominator.** Closed: landed or held runs.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-run --locked --test outcome_report report_
cargo test -p statecraft-cli --locked --test run_report run_report_
```
