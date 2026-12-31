---
id: "212-dry-run-no-credential"
title: "A dry run refuses where no provider credential is stored"
status: approved
implementation: in-progress
created: "2026-12-31"
summary: >
  Amends spec 094. In a home that holds no provider account and no token, run
  refuses before it starts anything. The dry run says that the launch decides
  it, and names doctor, because spec 094 section 3.3 leaves the question there.
  So a dry run can answer would-launch where run cannot launch. This lets the
  dry run learn that none is stored, and give run's own refusal. It still reads
  no value.
amends:
  - "094-run-dry-run-and-run-path-doctor"
extends:
  # The dry run's account step gives the refusal `run` gives.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "042-per-run-provider-configuration"
  - "094-run-dry-run-and-run-path-doctor"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Where the home holds no provider account and no token, run --dry-run reports the providerAccount step refused, with the code, kind, message and details run gives there, and answers would-refuse."
    anchor: "3-1-the-rule"
  - id: "I-1"
    kind: invariant
    text: "The dry run learns only that no credential is stored: it reads no stored credential's value, runs no credential helper, and names no value or path of one in its answer."
    anchor: "3-2-what-it-learns"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.3's table gives the result that row names."
    anchor: "3-3-scenarios"
    inputs:
      - "crates/statecraft-cli/src/dry_run.rs"
      - "crates/statecraft-cli/tests/run_dry_run.rs"
---

# 212: A dry run refuses where no provider credential is stored

## 1. Purpose

Spec 094 section 3.2 has the dry run evaluate every step of `run` that only
reads. One such step is left out: a home with no provider account and no token.
`run` refuses there, before its intent, with `no-account-headroom`. The dry run
reports the step as deferred to the launch and names `doctor`, because section
3.3 says that whether a token is present is `doctor`'s question. A person who
asks whether the run would launch is not told that it cannot.

## 2. Territory

The dry run in `crates/statecraft-cli/`. No unit is claimed. The change that
builds this adds the `extends` edge it needs.

## 3. Behavior

### 3.1 The rule

The last paragraph of spec 094 section 3.3 becomes:

> The dry run never reads the value of a stored credential, so it cannot print
> it. Where the home holds no provider account and no token, `run` refuses before
> its intent, and the dry run gives that same refusal: it learns that none is
> stored, and reads no value. `doctor` answers the same question for the host
> (section 3.5).

The step is `providerAccount`, and it calls what `run` calls.

### 3.2 What it learns

Whether an account's record, a token file or a configured helper exists. A file's
content is not opened for its value, and a helper is not started. A credential
that is stored and does not work, or that a helper cannot give, stays a fact of
the launch: the step `providerCredential` is deferred there, as before.

### 3.3 Scenarios

| Case | Required result |
|---|---|
| No account and no token | `providerAccount` is refused as `run` refuses; `would-refuse`, exit 1 |
| The same, beside `run` | The same exit code of the refusal, kind, message and details |
| A token stored as the default | `providerAccount` admitted, `providerCredential` deferred |
| A helper configured, which would record its start | As the row above; the helper did not start |
| An account recorded and no token of its own readable | `providerAccount` as `run` places it; `providerCredential` deferred |
| Any row | No stored value in the answer |

## 4. Out of scope

- Whether a stored credential is accepted by the provider.
- What `run` does and what `doctor` reports.

## 5. Resolved decisions

**2026-12-31 (owner's decision).** The dry run refuses where nothing is stored,
as `run` does. It learns only that, and reads no value.

**2026-12-31: the step is no longer left out.** Placement already looked at
what is stored without reading it, so the dry run gives its answer in every
case. Where an account is recorded and its token is gone, placement admits it as
`run` does, and the launch refuses.

## Verification

```verify:cli
cargo test -p statecraft-cli --locked --test run_dry_run
```
