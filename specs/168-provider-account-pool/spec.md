---
id: "168-provider-account-pool"
title: "The supervisor holds several provider accounts as one pool, places each attempt on one by rule and headroom, fails over only between attempts, and accounts usage per account by its credential type"
status: approved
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
extends:
  # The account store, the pool rule, the ledger, park and headroom, the
  # per-type forwarding and the gateway's 429 count.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The work order's providerAccount, the intent's providerAccount and the
  # usage members rateLimitedRequests and an optional cost.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The provider account and provider pool verbs, run --account and placement.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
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
| `anthropic`, `api-key` | the key, file or helper | the header form the owner-run measurement settles (section 5) |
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
   `api-only`. The default is `subscription-only` (section 5), so no
   metered spend happens until the operator sets another rule once.
3. **The limits.** An order with `budgetCost` (spec 095 section 3.4) is
   placeable only on an `api-key` account, since a subscription has no
   per-token price to count against (section 5).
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
afresh and skips the parked account (section 5).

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
its summed cost, the predictor of spend. Headroom is learned only from the
declared window and allowance and the observed `429` park: no response
header is read until an owner-run measurement has recorded each provider's
header names, never values, on both credential types (section 5). Spec 164
section 3.3 reads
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

**2026-12-19 (owner's decision): the open items as recommended.** Item 1:
the owner states what each provider's terms allow for pooling and mixing;
this spec asserts nothing about them, and the pool follows them. Item 2:
both credential types, an `anthropic` `api-key` account placeable only
after an owner-run measurement of its forwarding form through the gateway
(section 3.2 rule 3). Item 3: headroom comes from the declared window and
allowance and the observed `429` park, and no header is read before the
header names are measured (section 3.5). Item 4: the default rule is
`subscription-only` (section 3.3). Item 5: `budgetCost` places only on
`api-key` accounts. Item 6: an attempt whose account is parked runs on to
its own outcome. Item 7: with no eligible account the attempt is refused
`no-account-headroom`, and nothing waits. Item 8: the verbs are `provider
account` and `provider pool`, and `provider token` stays the single
`default` account.

**2026-12-19 (implementation): the untyped default, the usage shape and
the unmeasured key.** The account `default` that spec 101's single token or
helper reads as (section 3.7) is never parked and passes the rule and the
`budgetCost` filter, so a single-token home launches and limits exactly as
before (I-1); once `provider account set default --type` types it, it is an
account like any other. `usage.rateLimitedRequests` is written only when it is
not zero, and `usage.cost` is optional, written for every attempt but a
subscription's, so a record written before this spec reads and re-serializes
byte for byte. Until the owner measures the `anthropic` `api-key` forwarding
form, placement skips every such account `credential-route-unmeasured` and
the gateway has no api-key route; an api-key attempt's priced cost is
therefore tested at the accounting function, not end to end. The label
`default` is reserved for spec 101's store. A park lasts to the end of the
declared window containing the first `429`, windows counted from the account's
add time, or 15 minutes; a later park never shortens an earlier one. Among
eligible accounts a declared numeric headroom sorts before `not-recorded`,
and the least recently placed is read from the ledger's `at`. Each ledger line
also names the account's `credentialType`, and `requests` is the per-model
request count plus the provider's rejected requests.

**2026-12-19 (implementation): placement at the attempt launch.** Placement
runs for the authenticated Claude Code attempt launch only; judge sessions, captures and the Codex adapter resolve as
before and record no `providerAccount`. The placed credential is resolved
before admission and is the one the gateway, or the witnessed environment,
receives; a store that cannot be read refuses `provider-account-unavailable`,
exit 2, before the intent. That covers a credential lost between placement
and its read. A home with no account at all is refused `no-account-headroom`
naming `provider token set`. `provider account add` refuses input over 64 KiB
`credential-too-large` rather than storing part of it. After the outcome is
durable its ledger line is appended and a `429` parks the account; a failure of either is a warning on the
answer and changes no outcome, record or exit. Hosted record submission (spec
123), which sends exact bytes or nothing, withholds a record naming any label
but `default` as `account-label`, and the tests find no label in ledger lines,
hosted request bodies or the disclosure.

**2026-12-22 (implementation): the label in records follows spec 178.** That
approved spec, which amends this one, lets an attempt's intent hold the label
and sends none off the machine. The withholding above reads `providerAccount`
wherever a record holds it, the work order's pin included.

**2026-12-25 (implementation): the tests of spec 178.** The ledger lines, the
disclosure and the requests of a launch are scanned for a named account's
label in `crates/statecraft-cli/tests/provider_account.rs`, and so are both
forms of `run export`. `crates/statecraft-cli/tests/hosted_submit_records.rs`
reads the bytes a submission sends beside a withheld record. A work order's
digest covers the pinned label and is exported; it is not the label.

## 6. Open for the owner

Each item was closed by the owner on 2026-12-19 (section 5) as its
recommendation read; each is kept as a numbered item so references to it
hold. The measurements named here, of response headers, windows,
exhaustion signals and the API-key forwarding form, remain owner-run acts
before the behaviour that rests on each.

1. **Provider terms.** Closed: the owner states them; the spec asserts none.
2. **API keys versus subscription sign-ins.** Closed: both, an `anthropic`
   key placed only after the measurement.
3. **How headroom is learned.** Closed: declared window and allowance plus
   the observed park; header names measured first.
4. **The placement rule's default.** Closed: `subscription-only`.
5. **A cost limit on a subscription.** Closed: `budgetCost` places only on
   `api-key` accounts.
6. **An attempt whose account is parked.** Closed: it runs on.
7. **No eligible account.** Closed: refused `no-account-headroom`.
8. **The verb names.** Closed: `provider account` and `provider pool`.
9. **The label in records.** Settled by spec 178, which amends this one.

## Verification

Each line is one command; the tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-home --locked --test provider_pool
cargo test -p statecraft-home --locked --lib provider_token::gateway::usage
cargo test -p statecraft-run --locked --test work_order account_
cargo test -p statecraft-cli --locked --test provider_account
```
