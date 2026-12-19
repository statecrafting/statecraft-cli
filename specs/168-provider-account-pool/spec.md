---
id: "168-provider-account-pool"
title: "The supervisor holds several provider accounts as one pool, places each attempt on one by rule and headroom, fails over only between attempts, and accounts usage per account by its credential type"
status: draft
implementation: pending
created: "2026-12-18"
summary: >
  Amends specs 006, 042, 051, 080, 095 and 101. The home holds several
  provider accounts, each with an opaque label, a random reference and a
  credential type, subscription or api-key. Each attempt is placed on one
  by the work order, the operator's rule, park state and headroom, and its
  gateway holds that credential for its whole life; a rate-limited account
  is parked and the next attempt goes elsewhere. Usage is accounted per
  account: an API key's as priced cost, a subscription's as utilisation and
  headroom, never a per-token price. This is the account model spec 164
  reads. A cell is told only a reference and a headroom word.
amends:
  - "006-command-surface"
  - "042-per-run-provider-configuration"
  - "051-host-held-provider-credentials"
  - "080-work-order-and-questions"
  - "095-gateway-usage-and-spend-limits"
  - "101-provider-token-helper"
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "042-per-run-provider-configuration"
  - "051-host-held-provider-credentials"
  - "055-codex-adapter"
  - "080-work-order-and-questions"
  - "095-gateway-usage-and-spend-limits"
  - "101-provider-token-helper"
  - "114-spend-limits-fail-closed"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The product home holds any number of provider accounts, each with an operator-chosen label, a reference minted from random bytes at add, a provider, a credential type subscription or api-key, a backend file or helper (spec 101), and for a subscription an optional declared window; only the supervisor reads a credential, and none is written to a record, log, answer or file outside the account's owner-only store."
    anchor: "3-1-the-account"
  - id: "R-2"
    kind: requirement
    text: "Before an attempt's intent, the supervisor places it on exactly one account by section 3.3's order, and the intent records the account's label, reference, credential type, declared window, the rule in force and the placement reason, written once before any effect; with no eligible account the attempt is refused no-account-headroom with exit 2 and starts nothing."
    anchor: "3-3-placement"
  - id: "R-3"
    kind: requirement
    text: "An attempt's gateway is opened with its placed account's credential only, forwards it in the form section 3.2 states for that credential type, and holds it until the attempt has an outcome; no request of an attempt is ever forwarded under another account's credential."
    anchor: "3-4-failover-at-attempt-boundaries"
  - id: "R-4"
    kind: requirement
    text: "A provider 429 to a usage-bearing request is counted under usage.rateLimitedRequests and parks the account until section 3.4's time; placement skips a parked account; the attempt that saw it is neither moved nor stopped by the park."
    anchor: "3-4-failover-at-attempt-boundaries"
  - id: "R-5"
    kind: requirement
    text: "An attempt on an api-key account records spec 095's priced cost; an attempt on a subscription account records tokens and requests and no usage.cost member, and adds to its account's utilisation in the current declared window; each outcome appends one line to the home's account ledger naming the reference, never the credential."
    anchor: "3-5-accounting-per-account"
  - id: "I-1"
    kind: invariant
    text: "A home holding only spec 101's single token file or helper, with no rule set, launches, forwards, limits and records usage exactly as specs 051, 095, 101 and 114 require today; the only additions are the intent's providerAccount naming the account default with credentialType not-recorded, and its ledger line."
    anchor: "3-7-the-existing-single-token"
  - id: "I-2"
    kind: invariant
    text: "No credential, and no hash, prefix, length or other value derived from one, and no account label, is sent to a cell or any network peer other than the provider authority the gateway forwards to; a cell is told an account's reference and its headroom word only."
    anchor: "3-6-what-a-cell-sees"
  - id: "V-1"
    kind: verification
    text: "Against a recording stand-in provider, a pool of a subscription and an api-key account places attempts as each rule orders; a 429 parks the account, the attempt that saw it runs on under the same credential and the next attempt is placed on the other account; no eligible account refuses no-account-headroom; a subscription attempt records no cost and an api-key attempt records priced cost; a single-token home records as before; and a scan of every record, ledger line and hosted request body finds no credential byte and no label."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/provider_token.rs"
      - "crates/statecraft-home/src/provider_token/helper.rs"
      - "crates/statecraft-home/src/provider_token/gateway.rs"
      - "crates/statecraft-home/src/provider_token/gateway/usage.rs"
      - "crates/statecraft-run/src/work_order.rs"
      - "crates/statecraft-run/src/usage.rs"
      - "crates/statecraft-cli/src/attempt.rs"
---

# 168: The provider account pool

## 1. Purpose

The operator holds several subscriptions and API keys across two providers
and wants them used as one resource. Today the product holds one: spec 101
stores one token as a file or one helper, refusing a second
(`crates/statecraft-home/src/provider_token.rs`, `set`, `resolve`), and
spec 051's gateway forwards that one token for every attempt. Usage is
counted per attempt (spec 095) and never per account, and nothing records
whether the token is a subscription sign-in or a metered key, which is
spec 164 section 3.5 gap 1, `credential-type-not-recorded`.

## 2. Territory

This spec establishes no file. The implementing change declares additive
`extends` edges on `crates/statecraft-home/` (spec 002's: the account store,
the ledger, per-type forwarding, the 429 count), `crates/statecraft-run/`
(spec 003's: the work order, intent and usage members) and
`crates/statecraft-cli/` (spec 006's: the verbs and placement). A draft
declares none.

## 3. Behavior

### 3.1 The account

`provider account add <label> --provider <anthropic|openai> --type
<subscription|api-key> [--window <duration>] [--allowance-tokens <n>]`
reads the credential from standard input as `provider token set` does, or
takes `--helper [--timeout] [--cache] -- <program> [<argument>...]` as
spec 101 section 3.1 states it. It writes
`credentials/accounts/<label>/account.json` with the credential file or the
helper document beside it, under spec 101's discipline: owner-only
directory, `0600` file, no-replace, no link followed.

| Member | Rule |
|---|---|
| `label` | `[a-z0-9][a-z0-9-]{0,31}`. The operator's handle; an address or a name cannot be spelled in it. |
| `reference` | 16 bytes from `/dev/urandom`, hex, minted at add and never derived from the credential. What a record outside the home and a cell may name. |
| `provider` | `anthropic` or `openai`; an adapter's route names the provider it accepts. |
| `credentialType` | `subscription` or `api-key`. Set at add, changed by `provider account set <label> --type`. |
| `backend` | `file` or `helper` (spec 101). |
| `window` | A subscription only: `--window` 1 minute to 31 days, and optional `--allowance-tokens`. Absent, headroom is `not-recorded` (section 3.5). |

`provider account list` shows each account's members, park state and
headroom, never a credential, an argument vector or a length. `provider
account remove <label>` removes its directory. `provider pool rule <rule>`
writes the rule (section 3.3) to `credentials/accounts/pool.json`. No
repository declaration, team policy or run argument can name a credential
(spec 101 section 3.4).

### 3.2 Storage and forwarding by credential type

| Provider, type | Stored as | Forwarded as |
|---|---|---|
| `anthropic`, `subscription` | the `claude setup-token` token, file or helper | `Authorization: Bearer`, as the gateway does today (`gateway.rs`, upstream head) |
| `anthropic`, `api-key` | the key, file or helper | the header form the measurement of section 6 item 2 settles |
| `openai`, either | the document Codex reads as `auth.json` (spec 055 section 5, 2026-11-01) | no gateway route exists (spec 095 section 3.5) |

1. The child holds the per-attempt token only, delivered as spec 051
   section 5 states, whatever the account's type.
2. A Claude Code operator login in the macOS Keychain is never read
   directly; a helper the operator configures may read it (spec 101 section
   3.2 rule 2). Spec 042's rule against falling back to it holds.
3. An `api-key` account on `anthropic` is placeable only once its
   forwarding form is measured through the gateway; until then placement
   skips it with reason `credential-route-unmeasured`.
4. An `openai` account is stored and listed but `not-placeable` until a
   Codex gateway route exists (spec 095 section 4): a document in a per-run
   `CODEX_HOME` would put the credential in the child's files.

### 3.3 Placement

Before an attempt's intent the supervisor filters the accounts of the
adapter's provider, in this order, recording the first reason each was left
out:

1. **The work order's pin.** Spec 080 section 3.1 gains an optional
   `providerAccount` member, `--account <label>`; when set, only that
   account is eligible. A retry copies it. It is in the order's digest only
   when set.
2. **The rule.** `subscription-only`, `subscription-first`, `api-first`,
   `api-only` (section 6 item 4 for the default).
3. **The limits.** An order with `budgetCost` (spec 095 section 3.4) is
   placeable only on an `api-key` account, since a subscription has no
   per-token price to count against (section 6 item 5).
4. **Park state** (section 3.4) and section 3.2 rules 3 and 4.

Among the eligible, the rule's preferred type comes first, then the most
headroom (section 3.5), then the account least recently placed, then label
order. The intent's `detail.providerAccount` records `label`, `reference`,
`credentialType`, `window`, `rule` and `reason` (`pinned`, `preferred`,
`overflow`), before any effect. With no eligible account the attempt is
refused `no-account-headroom`, exit 2, naming each account's reason. Nothing
waits for an account to recover; that is quota parking (spec 095 section 4).

### 3.4 Failover at attempt boundaries

An attempt's gateway (spec 051 section 3.1) is opened with its account's
credential and holds it until the attempt has an outcome. It never changes
credential for that attempt.

The usage tap of spec 095 section 3.1 counts a `429` to a usage-bearing
request under a new `usage.rateLimitedRequests`, besides its `4xx` count
under `rejectedRequests`. The first such answer parks the account until the
declared window's end, or for 15 minutes when none is declared. The attempt
that saw it runs on under its own credential to whatever outcome it
reaches. The next attempt, whether retry, rework or loop step, is placed
afresh and skips the parked account (section 6 item 6).

### 3.5 Accounting per account

| Type | Outcome's `usage` | Ledger line |
|---|---|---|
| `api-key` | tokens per model and `cost` from spec 095's catalog | reference, tokens, cost with catalog identity, requests, `rateLimitedRequests` |
| `subscription` | tokens per model; no `cost` member | reference, tokens, requests, `rateLimitedRequests`, window start |
| `not-recorded` | as spec 095 today | reference `default`, tokens, requests, `rateLimitedRequests` |

The ledger is `credentials/accounts/ledger.jsonl` in the product home, one line per
concluded gateway attempt, appended by the supervisor beside the outcome.

A subscription's **utilisation** is the tokens and requests its ledger lines
hold inside the current window. Its **headroom** is the declared allowance
less that utilisation when an allowance is declared; `parked` while parked;
otherwise `not-recorded`. No catalog price is applied to a subscription's
tokens, so no figure reads as what it cost. An api-key account's report is
its summed cost, the predictor of spend. Spec 164 section 3.3 reads
`detail.providerAccount` and this `usage` and closes its gap 1.

### 3.6 What a cell sees

Platform spec 017 section 3, as the requester states it, names a provider
account in its Execution block and "the scheduling of attempts across hosts
and provider accounts and the headroom signal". To a cell a host discloses,
per account, only its `reference`, its `provider`, and one headroom word:
`available`, `parked` with the park's end, or `not-recorded`. The label,
the type, the credential, the window and the ledger stay on the host. An
Execution block that names a reference pins the attempt to that account as
section 3.3 rule 1 does. The route that carries these is a hosted client
amendment's (spec 154's draft names the boundary, not the wire).

### 3.7 The existing single token

A home with spec 101's token file or helper document and no `credentials/accounts/`
directory is read as one account labelled `default`, with the fixed
reference `default`, of type `not-recorded`, placeable under any rule; all
else is as today (I-1). `provider account set default --type <type>` types
it without re-entering the credential. `provider token set` is unchanged,
and refuses when `credentials/accounts/` holds an account named `default`.

### 3.8 The amended specs

Spec 006 section 3.1 gains five rows owned by `002` (`provider account
add`, `list`, `set`, `remove`; `provider pool rule`) and `run --account`.
Spec 042 section 3.2 rule 1 and spec 101 section 3.1: the home may hold one
credential per account. Spec 051 section 3.1: "the operator's token" is the
placed account's, forwarded per section 3.2. Spec 080 section 3.1 gains
`providerAccount`. Spec 095 sections 3.1 and 3.3: `usage` gains
`rateLimitedRequests`, and a subscription attempt records no `cost`. No
acceptance command is replaced, so no `amends_verification`.

## 4. Out of scope

- Moving an attempt between accounts while it runs.
- Waiting for an account to recover, and any limit across runs.
- A Codex gateway route and the `openai-responses` dialect's fields.
- Reading a provider's billing or usage API.
- The hosted route that carries section 3.6, and the cell's scheduling.

## 5. Resolved decisions

**2026-12-18: the owner's direction, relayed for the owner.** Several
Claude and ChatGPT subscriptions and API keys are one resource on spec
051's gateway. Credentials are the supervisor's only and none leaves the
host. An attempt is placed by headroom, the limits of specs 095 and 114 and
the work order; a rate-limited or exhausted account fails over at attempt
boundaries, never mid-attempt; usage is accounted per account; the cell
sees only an opaque account reference and a headroom signal. Credential
type is a per-account choice, easy to set and to mix: a subscription
reports utilisation and headroom, an API key reports cost, and an
operator-set rule orders them. This spec records the account, its type and
the subscription window that spec 164 reads.

## 6. Open for the owner

What is not known today, each made a measurement rather than an assumption:
which response headers each provider sends on subscription and on API-key
traffic and whether any states a remaining allowance (the gateway reads no
header; spec 095 reads usage fields only); a subscription's window length,
start and allowance; how each provider signals an exhausted subscription
(spec 095 counts any non-`2xx` only by class, `rejectedRequests` `4xx`);
and whether Claude Code works through the gateway with an API key swapped
in for its OAuth token (spec 051 measured only the OAuth route).

1. **Provider terms.** Question for the owner: what do each provider's
   terms allow for pooling several subscriptions held by one person under
   one supervisor, and for mixing them with API keys? This spec asserts
   nothing about any provider's terms. Options: (a) the owner states what
   is allowed per provider before ratification; (b) ratify with a rule that
   refuses more than one `subscription` per provider until stated.
   Recommendation: (a). Consequence: the pool follows the terms.
2. **API keys versus subscription sign-ins.** Options: (a) both types, with
   an `anthropic` `api-key` placeable only after an owner-run measurement
   of the forwarding form (`x-api-key`, or `Authorization: Bearer`, and the
   `anthropic-beta` OAuth value the child sends) through the gateway; (b)
   subscriptions only. Recommendation: (a). Consequence: API keys are
   stored at once and placed after one live measurement (provider usage,
   so the owner's act).
3. **How headroom is learned.** Options: (a) the declared window and
   allowance plus the observed 429 park, and an owner-run measurement of
   each provider's response header names (never values) on both types
   before any header is read; (b) read rate-limit headers now.
   Recommendation: (a). Consequence: an undeclared subscription's headroom
   is `not-recorded`; (b) would rest on unmeasured names.
4. **The placement rule's default.** Options: (a) `subscription-only`; (b)
   `subscription-first`, API keys as overflow; (c) `api-only`.
   Recommendation: (a). Consequence: no metered spend happens until the
   operator sets (b) or (c) once, since spending money is reserved.
5. **A cost limit on a subscription.** Options: (a) `budgetCost` places
   only on `api-key` accounts; (b) count a list-price equivalent on a
   subscription. Recommendation: (a). Consequence: a subscription attempt
   is bounded by tokens and seconds only; no per-token price is pretended.
6. **An attempt whose account is parked.** Options: (a) it runs on to its
   own outcome; (b) the supervisor ends it `interrupted` under
   `account-parked` so the retry moves. Recommendation: (a). Consequence:
   an attempt may spend its time budget on provider retries.
7. **No eligible account.** Options: (a) refuse `no-account-headroom`; (b)
   wait for a park to end. Recommendation: (a). Consequence: the loop stops
   with the word; waiting stays out of scope.
8. **The verb names.** Options: (a) `provider account` and `provider pool`;
   (b) extend `provider token`. Recommendation: (a). Consequence:
   `provider token` keeps its meaning as the single `default` account.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-home --locked --test provider_pool
cargo test -p statecraft-home --locked --lib provider_token::gateway::usage
cargo test -p statecraft-run --locked --test work_order account_
cargo test -p statecraft-cli --locked --test provider_account
```
