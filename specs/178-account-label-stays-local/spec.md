---
id: "178-account-label-stays-local"
title: "A provider account's label may sit in a local record, and never in a ledger line, a request body, a disclosure or anything else that leaves the machine"
status: approved
implementation: in-progress
created: "2026-12-22"
summary: >
  Amends spec 168. Its R-2 has the attempt's intent record the account's
  label, and its V-1 says a scan of every record finds no label, so both
  cannot hold. This spec narrows V-1: the label may sit in a record kept on
  the host, where the operator who chose it reads it, and appears in no
  ledger line, no request body, no disclosure and nothing else that leaves
  the machine. I-2, that no label reaches a network peer, is unchanged.
amends:
  - "168-provider-account-pool"
extends:
  # The tests of what leaves the machine, in the crate of the verbs.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "123-run-record-submission"
  - "168-provider-account-pool"
obligations:
  - id: "R-1"
    kind: requirement
    text: "An account's label is written only to the host's own stores: the account store and the records of attempts the host ran. It appears in no line of the account ledger, no request body the product sends, no disclosure to a cell, and no export or other output addressed to another machine."
    anchor: "3-1-where-the-label-may-sit"
  - id: "R-2"
    kind: requirement
    text: "A record that names a label other than default is not submitted to a cell: submission sends a record's exact bytes or nothing, so it withholds the record, naming the reason account-label, and never edits the label out."
    anchor: "3-2-records-that-are-submitted"
  - id: "V-1"
    kind: verification
    text: "Spec 168 V-1 with its last clause read as: a scan of every record, ledger line, hosted request body and disclosure finds no credential byte, and a scan of every ledger line, hosted request body and disclosure finds no label; and a submission holding a record that names a label other than default sends no byte of it and reports account-label."
    anchor: "verification"
    inputs:
      - "crates/statecraft-cli/src/launch.rs"
      - "crates/statecraft-cli/src/record_submission.rs"
---

# 178: An account's label stays on the machine

## 1. Purpose

Spec 168 R-2 records the placed account's label in the attempt's intent, so
that an operator reading a local record sees the name they chose. Its V-1
asks for a scan of every record that finds no label. An implementation can
satisfy one or the other. The property that protects the operator is I-2:
no label is sent to a cell or any other network peer. This spec keeps R-2 and
I-2 as written and narrows V-1 to match them.

## 2. Territory

This spec establishes no file. Spec 168's implementing change carries the
behavior and its tests, under the `extends` edges it declares. The tests that
change lacked are added under this spec's own edge.

## 3. Behavior

### 3.1 Where the label may sit

| Place | Label |
|---|---|
| `credentials/accounts/<label>/` and the answers of `provider account` | yes |
| An attempt's intent in the host's own record | yes, as spec 168 R-2 |
| `credentials/accounts/ledger.jsonl` | no; the reference |
| A request body to a cell or any other peer | no |
| The host's disclosure to a cell (spec 168 section 3.6) | no; the reference |
| An export or any other output addressed to another machine | no |

No credential byte sits in any of them but the account's own store.

### 3.2 Records that are submitted

Hosted record submission (spec 123) sends a record's exact bytes or does not
send it, so it cannot drop one member. A record that names a label other than
`default` is withheld, and the answer names the reason `account-label`.
`default` is the fixed name of spec 101's single token, tells a reader
nothing the operator chose, and is submitted as before.

## 4. Out of scope

- A record form that carries only the reference, so that a pooled attempt's
  record could be submitted. That would change spec 168 R-2.
- Any change to placement, accounting or the park.

## 5. Resolved decisions

**2026-12-22 (owner's decision): the label may sit in local records.** Spec
168 section 6 item 9, option (a): the label may sit in local records, and
never in a ledger line, request body, disclosure or anything that leaves the
machine. The owner ratifies this spec by their signature on the pull request
that adds it as `approved`.

## 6. Open for the owner

Nothing.

## Verification

The tests are written by spec 168's implementing change and, where it had none,
under this spec's own edge.

```verify:cli
cargo test -p statecraft-cli --locked --test provider_account
cargo test -p statecraft-cli --locked --test hosted_submit_records account_label
```
