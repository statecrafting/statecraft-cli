---
id: "216-acceptance-without-a-session"
title: "The acceptance record behind a delegated decision is judged by its host's signature and its tree and need not name a session, and the authoring attempt's session gets a record that can be sent"
status: approved
implementation: in-progress
created: "2027-01-01"
summary: >
  Amends specs 170 and 123. Spec 170 section 3.4 has every record of the evidence name the
  provider session that produced it. An acceptance is formed by the verb accept,
  in the operator's process, and no provider session produces it, so it names
  none and every delegated decision counts as none. This spec lowers that
  requirement for the acceptance alone. Its host's enrolled signature and its
  binding to the candidate tree stand in its place. The rule for judge records
  does not change: at least one must come from another recorded session. The
  authoring attempt's session is compared with it, and the only record that names
  that session holds local paths, so it is never sent. A small record of its own
  now names it.
amends:
  - "123-run-record-submission"
  - "170-admission-policy-v3"
extends:
  # Section 3.1 in the evaluator, and the record of section 3.3 in the reader.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-envelope/" }, nature: additive }
  # Section 3.3: the launch writes the record and `hosted submit-records` sends it.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "005-acceptance-and-evidence"
  - "082-judges-and-decision"
  - "123-run-record-submission"
  - "127-host-signing-key"
  - "170-admission-policy-v3"
  - "204-host-key-enrolled-by-act"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Spec 170 section 3.4 rule 3 no longer asks a session identity of the acceptance record: the evaluator counts an acceptance that names none, and compares none it is given with the authoring attempt's; every other condition of section 3.4 on the acceptance holds unchanged, its word, its tree and its qualifying signature, and an acceptance that fails one counts the decision as none."
    anchor: "3-1-the-acceptance"
  - id: "R-2"
    kind: requirement
    text: "Every judge record is held to spec 170 section 3.4 rule 3 as written: its session identity is recorded and differs from the authoring attempt's, which is recorded too, and for a kind critical_decision_kinds names it comes from a host other than the authoring attempt's or from the cell."
    anchor: "3-2-the-judges"
  - id: "R-3"
    kind: requirement
    text: "When an attempt's provider session reported its identity, the launch appends one evidence record of subject attempt-session before the attempt's outcome, holding the adapter, the model and that session identity and nothing else; hosted submit-records admits that subject with kind evidence and sends it against the attempt's base; the authoring attempt's session is read from it, and where it is absent or its signature does not qualify the delegated decision counts as none."
    anchor: "3-3-the-session-of-the-authoring-attempt"
  - id: "I-1"
    kind: invariant
    text: "No existing record changes form: an acceptance and an outcome gain and lose no member, and none already written is rewritten or signed after the fact; every undelegated decision, every evaluation under policy versions 1 and 2 and under version 3 switched off, and every other condition of spec 170 are unchanged."
    anchor: "3-4-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.5's table gives the result that row names, from a fixture in which every other condition of spec 170 holds; and a launched attempt of a fixture repository leaves one attempt-session record, signed when the host has a key, which hosted submit-records sends from a home whose path is known to it while it withholds that attempt's outcome as local-path."
    anchor: "3-5-scenarios"
    inputs:
      - "crates/statecraft-envelope/src/admission.rs"
      - "crates/statecraft-envelope/tests/admission_policy_v3.rs"
      - "crates/statecraft-cli/src/launch.rs"
      - "crates/statecraft-cli/src/record_submission.rs"
      - "crates/statecraft-cli/tests/hosted_submit_records.rs"
---

# 216: An acceptance needs no session

## 1. Purpose

Spec 170 section 3.4 says what shows that a delegated decision is independent of
the work it decides: one acceptance and at least one judge record. Its rule 3 has
each of them name "the session that produced it: host, run, attempt and the
provider's session identity", says that none may be absent, and has each differ
from the authoring attempt's.

A judge is a provider session, and its record names it. An acceptance is not. The
verb `accept` forms it in the operator's own process, which runs the suite the
spec declares, and no provider takes part. Spec 082 defines a session identity for
the builder and the judges and none for an acceptance. So the record has none to
name, the evaluator answers `evidence-session-unrecorded`, and no delegated
decision can ever count.

**This spec lowers a requirement of approved text.** An acceptance no longer has
to name a session. Section 3.1 says what stands in its place, and section 3.6 what
that does not prove.

**A second gap would keep every decision at none.** The judges' sessions are compared
with the authoring attempt's, read from that attempt's own signed record. One record
names it: the attempt's outcome, in `providerSession.session`. That outcome also
holds the paths of the confinement and of the startup records, which lie in the
product home, and spec 123 section 3.4 withholds a record that holds such a path.
All 21 outcomes found in one operator's records on 2027-01-01 are withheld so, and
`--include-repository-paths` does not help, since those paths are not the
repository's. The cell never receives the session to compare with.

## 2. Territory

This spec establishes no file. The implementing change edits the evaluator in
`crates/statecraft-envelope/`, the launch and `hosted submit-records` in
`crates/statecraft-cli/`, and their tests, and declares its `extends` edges there.
This text declares none.

## 3. Behavior

### 3.1 The acceptance

The rule, in the words the platform's two texts use too (section 3.7):

> The acceptance record is bound to the candidate tree and signed by the enrolled
> key of the host that its host signature names. It names no session, and none is
> asked of it. Each judge record names the session that produced it, and that
> session, as recorded, is not the authoring attempt's. Where the kind is critical,
> each judge record comes from a host other than the authoring attempt's, or from
> the cell.

So spec 170 section 3.4 rule 3 applies to the judge records and no longer to the
acceptance. What an acceptance must meet is the rest of that section, unchanged:

| Condition | Where it stands | What it shows |
|---|---|---|
| Its word is `accepted` | rule 1 | the suite the spec declares passed |
| Its tree is the registration's `tree`, format included | rule 2 | it is about this candidate |
| It is signed by the enrolled key of the host its signature names, or is the cell's own record, signed by the issuer | rule 4, and spec 204 for a key enrolled by an act | the product on that host wrote it |

An acceptance has no member for its host. The host is the `host_id` of the
signature line beside the record (spec 127 section 3.4), and enrolment is what ties
that id to the key. This is the host spec 170 rule 4 means by "names a host".

The signature is what shows that the session under judgment did not write the
acceptance. A supervised process can neither read nor write the host's key
directory (spec 127 R-2), so it can sign nothing. A session's name would rest on
that same signature and add nothing to it.

An acceptance with no such signature counts the decision as none: unsigned,
self-anchored, signed by another host's key or by one that is not enrolled or is
revoked. An acceptance recorded before the host had a key is such a one.

A session identity given with an acceptance is not compared with anything.

### 3.2 The judges

Nothing changes for a judge record. At least one must be in force with
`no-findings` and name this acceptance, and each that counts comes from a recorded
session other than the authoring attempt's. Where the policy names the decision's
kind in `critical_decision_kinds`, it also comes from another host or from the
cell. The independence of a delegated decision rests on this rule.

The authoring attempt's own session must still be recorded, since the judges' are
compared with it. It is read from section 3.3's record, and never from the `builder`
a verdict states.

### 3.3 The session of the authoring attempt

When the provider's session has reported its identity, the launch appends one more
record before the attempt's outcome:

| Member | Value |
|---|---|
| kind and subject | `evidence`, `attempt-session` |
| run and attempt | the attempt's |
| `adapter`, `model`, `session` | what the outcome's `providerSession` holds |

It is signed as every appended record is (spec 127). It holds no path, no account
and no text of the session, so spec 123 section 3.4 has no reason to withhold it.
Spec 123 section 3.3's table gains the row `attempt-session`, evidence, no
operator-typed text. Like the outcome it is submitted against the attempt's base.

**What the cell learns by it.** The cell then holds the provider's session identity of
every attempt whose records are submitted. Until now it received only the judges', and
the builder's of an attempt that was judged, which each verdict states. The identity
opens nothing at the cell, but the provider knows the session by it.

This record is "that attempt's own signed record" of spec 170 section 3.4 rule 3.
Where there is none, as for every attempt before this is built, and for one whose
session never reported an identity, the decision counts as none.

The outcome keeps its `providerSession`, and what reads it today reads it still.
Taking the paths out of the outcome instead would change a record many readers use,
and would still send the cell far more than one identity.

### 3.4 What does not change

The form of every record that exists today, every undelegated decision, versions 1 and 2, version 3
switched off, and every other condition of spec 170 and of the specs that amend
it. Whether the evidence shares the authoring host is still recorded with each
counted decision, and the acceptance's host still counts for that.

### 3.5 Scenarios

Every other condition of spec 170 holds in each row.

| The evidence | The decision |
|---|---|
| A signed acceptance that names no session, and a judge in another session | counts |
| The same, signed by the authoring host, for a kind that is not critical | counts, and is recorded as sharing the authoring host |
| An acceptance that names no session and is unsigned | none, `evidence-unsigned` |
| The same, signed by a key that is not enrolled, or by another host's key | none, `evidence-unsigned` |
| A signed acceptance of another tree | none, `acceptance-tree-mismatch` |
| A signed acceptance, and no judge in force with `no-findings` | none, `no-judge` |
| A signed acceptance, and a judge that names no session | none, `evidence-session-unrecorded` |
| A signed acceptance, and a judge in the authoring session | none, `same-session` |
| A critical kind: the acceptance and the judge from the authoring host, the judge in another session | none, by the judges' rule on another host |
| A critical kind: the acceptance from the authoring host, the judge from another host | counts |
| A signed acceptance, and an authoring attempt with no `attempt-session` record | none, `authoring-session-unrecorded` |

### 3.6 What this does not prove

For every kind, a critical one included, the acceptance may come from the authoring
host. That the evidence is independent of the author then rests on the judge records
alone.

A host's signature shows which host wrote the record. It does not show that the
host was sound. On a host that is itself compromised, the acceptance and, for a
kind that is not critical, the judge records can all be made there. That is the
residual of spec 170 section 3.4 rule 3, which the owner accepted on 2026-12-18,
and it is neither wider nor narrower here: such a host could as well have written
any session's name. An operator who will not accept it names the kind in
`critical_decision_kinds`.

### 3.7 The platform

Platform spec 021 B-4 and platform spec 009 section 3.6a ask a session of every
cited record in their own words. The platform amends both. The change here is not
released before those texts are approved, so that the cell and the reader never
differ on which decision counts. The platform also has to read the new subject: to a
reader that does not know it, it is a record of no known kind.

## 4. Out of scope

- The platform's text and its check of a delegate's act.
- Spec 165's exported statements, which name no session, host or signer and are
  no evidence here.

## 5. Resolved decisions

**2027-01-01 (owner's decision of that date, "all decisions as recommended (A)").**
An acceptance may stand without a session: its host's enrolled signature and its
binding to the candidate tree stand in for one. Sections 3.1 and 3.3 stand as
written. The answer does not ratify the draft.

- **What it costs.** It amends spec 170, and the platform amends two texts of its
  own (section 3.7).
- **Not chosen:** `accept` records an id of its own process, which is compared. That
  id is new at every `accept`, so it always differs from the authoring session's and
  the comparison can never fail. It would read as proof and be none.

**2027-01-02 (implementation): an authoring session that is not clear is none.** Two
`attempt-session` records of one attempt that name different sessions, or that different
hosts signed, supply none, and the decision counts as none,
`authoring-session-unrecorded`. Section 3.3 has the launch write one, so a second is not
the launch's. The cost is that a second record takes a decision out of the count.

## 6. Open for the owner

Nothing. Item 1 is answered in section 5.

## Verification

The tests are written by the implementing change.

```verify:cli
cargo test -p statecraft-envelope --locked --test admission_policy_v3
cargo test -p statecraft-envelope --locked --lib admission
cargo test -p statecraft-cli --locked --test hosted_submit_records
```
