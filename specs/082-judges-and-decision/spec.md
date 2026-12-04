---
id: "082-judges-and-decision"
title: "An accepted candidate is read by independent judges, decided land or hold on the record, and a landed one is delivered as a pull request"
status: approved
implementation: complete
created: "2026-12-03"
summary: >
  Amends specs 002, 003, 004, 005, 006, 063 and 080. The local loop stops at
  `accept`: nothing reads an accepted candidate a second time, nothing decides
  what happens to it, and no verb turns it into a pull request. This spec adds
  the three missing stages. `review run` starts judge sessions that can read
  the candidate and write nothing, each returning a structured verdict for
  one named check, bound to the candidate and to the acceptance it was read
  under. A decision of `land` or `hold` is recorded with who made it: an
  operator, or the project's committed policy, which lands only on an
  accepted candidate that every required judge passed. A held candidate is
  reworked as a new attempt that carries the findings, up to a bound.
  `land open` commits exactly the accepted candidate, pushes it and opens the
  pull request; CI, the AI review and the merge queue stay the outer gate,
  and nothing here merges.
amends:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "063-land-verbs"
  - "080-work-order-and-questions"
# This spec owns a new crate, `crates/statecraft-review/` (section 2). The
# `establishes` edge for it was added by the change that created the crate:
# the gate refuses a claim on a directory that does not exist yet
# (`index check --fail-on-unresolved`).
establishes:
  - { kind: directory, path: "crates/statecraft-review/" }
# The dependency lines the implementation changes, each named here beside the
# change that makes it (spec 044 section 3.3 as spec 072 reads it):
# "crates/statecraft-review/Cargo.toml" takes serde and serde_json at the
# versions the lockfile already holds, and the workspace's digest helper;
# "crates/statecraft-run/Cargo.toml" and "crates/statecraft-cli/Cargo.toml"
# take the review crate by path; "Cargo.lock" gains those edges and no
# package. Section 5 says why they are one change and what it does not grant.
extends:
  # The acceptance, verdict, decision and delivery records and their fold,
  # the rework attempt, and the slot a judge session holds.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The judge session's settings document, its exchange directory and its
  # launch.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The `review` member of the project block.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  # A confinement whose workspace is readable and not writable.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # `land open` and `land record`.
  - { spec: "063-land-verbs", unit: { kind: directory, path: "crates/statecraft-land/" }, nature: additive }
  # The verbs, `run --judges` and `run --rework`.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "015-managed-session-evidence"
  - "042-per-run-provider-configuration"
  - "048-run-operations"
  - "050-local-halt"
  - "062-review-verdict-status"
  - "063-land-verbs"
  - "068-finding-severity"
  - "078-managed-session-write-grant"
  - "080-work-order-and-questions"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A judge session is started only for the candidate of an attempt whose acceptance in force is accepted and whose candidate identity, recomputed, is the one that acceptance names; every other state refuses and starts nothing."
    anchor: "3-3-the-judge-session"
  - id: "R-2"
    kind: requirement
    text: "A judge session is a new provider session that never resumes the session that produced the candidate, is offered reading tools only, carries no write grant, and runs in a confinement in which the candidate's workspace is readable and not writable; its adapter, model and session identity are recorded beside the builder's with the independence they establish."
    anchor: "3-3-the-judge-session"
  - id: "R-3"
    kind: requirement
    text: "A verdict is exactly one of no-findings, findings or no-verdict; output that is missing, malformed, late, oversized or returned by a session that was refused a call is no-verdict, and no-verdict is never counted as no-findings."
    anchor: "3-4-the-verdict"
  - id: "I-1"
    kind: invariant
    text: "A verdict counts toward a decision only while the candidate identity and the acceptance record it is bound to are the ones in force; a findings verdict bound to the candidate identity holds under any acceptance of that candidate."
    anchor: "3-5-what-a-verdict-is-bound-to"
  - id: "R-4"
    kind: requirement
    text: "A decision is land or hold and no third value, is recorded with the operator or the policy that made it and with every verdict it considered, and a land is recorded only for a candidate whose acceptance in force is accepted."
    anchor: "3-6-the-decision"
  - id: "R-5"
    kind: requirement
    text: "Without a committed policy that says otherwise no candidate is decided land except by a named operator; a policy lands only when the acceptance is accepted, the attempt's tamper findings were checked and are empty, the candidate touches no authority-set path, and every required check has the required count of counting no-findings verdicts and no blocking finding; in every other case the policy's decision is hold, naming each unmet condition."
    anchor: "3-7-the-policy"
  - id: "R-6"
    kind: requirement
    text: "A rework is a new attempt of the same run, started from the held candidate, whose prompt carries the held decision's findings as delimited data; it is refused when the run has reached its attempt bound, and no flag raises the bound."
    anchor: "3-8-rework"
  - id: "R-7"
    kind: requirement
    text: "land open acts only on a land decision in force, delivers one commit whose tree is the accepted candidate's tree on the run's base revision, and never merges, arms, approves, force-pushes or opens a second pull request for one candidate; it refuses inside a run attempt."
    anchor: "3-9-delivery"
  - id: "R-8"
    kind: requirement
    text: "The pull-request body is built from the record under labels this product fixes and contains no text a session or an operator typed; the run record names the delivered commit, the branch, the pull request and, once read, the merge commit."
    anchor: "3-10-what-links-the-run-to-the-merge"
  - id: "I-2"
    kind: invariant
    text: "No session, builder or judge, is given a Git, signing or GitHub credential; delivery runs in the operator's own process, outside every confinement."
    anchor: "3-9-delivery"
  - id: "V-1"
    kind: verification
    text: "A judge is refused for a candidate that is not accepted or has moved; a judge session cannot write the workspace; a malformed, missing or refused verdict is no-verdict; a verdict stops counting when the acceptance is replaced and a finding survives it; with no policy only an operator lands; a policy lands only on the full condition and otherwise holds naming what failed; a rework carries the findings and is refused at the bound; delivery commits the accepted tree, opens one pull request, resumes after a failed push and is refused without a land decision."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/record.rs"
      - "crates/statecraft-land/src/lib.rs"
---

# 082: Judges, the decision, and delivery

## 1. Purpose

The local loop is `work list`, `run`, `accept`, and then a person. Spec 003
starts an attempt, spec 005 judges the candidate with the checks the base
declares, and spec 063 carries a pull request to the default branch once
somebody has opened one. Between `accept` and that pull request there is
nothing: no second reading of the candidate, no record that anyone decided to
land it, and no verb that publishes it. An operator does all three by hand,
which is what keeps this product from building anything unattended.

This spec is those three stages, and it is written so that a driver can run
them without a person for as long as the record gives it grounds to, and
stops at a named state when it does not. The driver itself, the thing that
iterates `work list`, is not here (section 4). The verbs are.

Two words are already taken, and this spec keeps away from both:

- **"The judge"** in spec 029 and in an intent's `judge` member is the
  spec-spine executable that answers this product's questions. A judge in
  this spec is a provider session that reads a candidate. Records and JSON
  call it a `reviewJudge` and never write a bare `judge` key.
- **`review status <pr>`** (spec 062) reads the hosted AI review of a pull
  request's head through `gh`. It takes a pull-request number and reads
  GitHub. Every `review` verb here takes `<path> <run-id>`, reads and writes
  the local run record, and never reads GitHub. The two meet only after
  delivery, when the pull request this spec opened gets its own hosted
  review, which `land arm` reads as before.

## 2. Territory

- `crates/statecraft-review/`, a new crate this spec owns: check
  definitions, the judge's inputs and their digests, the verdict reader, the
  policy evaluation, the decision. It launches nothing;
  `crates/statecraft-run/` and `crates/statecraft-home/` do, and call it.
  The gate refuses a claim on a directory that does not exist, so the first
  implementing change adds this spec's `establishes` edge with the crate.
- `crates/statecraft-run/` (spec 003's, extended): four evidence subjects
  and their fold, the rework attempt.
- `crates/statecraft-home/` and `crates/statecraft-adapter/` (specs 002 and
  004, extended): the judge session's launch and its confinement.
- `crates/statecraft-environment/` (spec 002's, extended): the `review`
  member of the project block.
- `crates/statecraft-land/` (spec 063's, extended): `land open`, `land
  record`.
- `crates/statecraft-cli/` (spec 006's, extended): the bindings.

## 3. Behavior

### 3.1 The verbs

| Verb | Does |
|---|---|
| `run <path> <spec-id> --judges <n>` | Records `judges` in the work order (section 3.2). |
| `review run <path> <run-id> [--check <name>]... [--judges <n>] [--adapter <name>] [--budget <duration>]` | Starts the judge sessions still owed for the run's latest attempt and records their verdicts. |
| `review show <path> <run-id>` | The account of section 3.11: acceptance, each check asked beside what came back, the decision in force, delivery, and the next step. Writes nothing. |
| `review decide <path> <run-id>` | Evaluates the committed policy and records its decision. |
| `review land <path> <run-id> <operator> <reason...>` | Records an operator's `land`. |
| `review hold <path> <run-id> <operator> <reason...> [--finding <id>]...` | Records an operator's `hold`, naming the findings a rework carries (all of them when none is named). |
| `run <path> <spec-id> --rework <run-id>` | Starts the rework attempt of section 3.8. |
| `land open <path> <run-id>` | Delivers a landed candidate as a pull request (section 3.9). |
| `land record <path> <run-id>` | Reads that pull request and records how it ended (section 3.10). |

Every verb supports `--json` (spec 006 section 3.4) and exits in spec 006
section 3.3's vocabulary; section 3.11 places each. Each verb that writes
takes the repository lock of spec 003 section 3.1.4 rule 7.

### 3.2 Checks

A judge reads a candidate for exactly one **check**. A check is a name and
the instructions a judge is given under it. Two are built in:

| Check | Asks |
|---|---|
| `spec-conformance` | Whether the change does what the spec's obligations in force require, contradicts none of them, and changes nothing the spec gives no reason for. |
| `coverage` | Whether each obligation in force is exercised by a test the candidate contains. A finding names the obligation. |

A project declares more in the project block of its committed
`.statecraft/environment.json`:

```json
"project": { "review": { "checks": { "security": { "instructions": "docs/review/security.md" } } } }
```

A name is lowercase letters, digits and hyphens, and is not a built-in name
or `acceptance`. `instructions` is a workspace-relative path to a committed
UTF-8 file of at most 16 KiB. It is read at the run's base revision and never
from the candidate (constitution VII), and a declaration that is malformed or
names a file the base does not hold refuses the verb that needed it, naming
the entry.

Spec 080 section 3.8 defined one name for a work order's review list,
`acceptance`, and refuses a name no approved spec defines. This spec defines
the two above and admits a name the project declares. `acceptance` stays what
spec 080 made it: spec 005's `accept`. It is answered by the acceptance
record and is never given to a judge.

The work order gains a member, `judges`: how many judge sessions each check
gets. `--judges <n>`, default 1, at most 3, covered by the work order's
digest as its other members are.

The checks `review run` runs are the judge checks of the run's review list,
those the policy requires (section 3.7) and those its own `--check` names. A
name not yet in the review list is appended to it by the verb's intent, which
is the addition spec 080 section 3.8 allows; nothing is removed. When that
leaves no judge check, the check is `spec-conformance`, recorded as
defaulted. `review run --judges` may raise the run's count and never lowers
it.

### 3.3 The judge session

`review run` refuses, starting nothing, unless all of these hold for the
run's latest attempt:

1. The project is armed and no halt denies run admission (spec 050).
2. The attempt has an **acceptance in force** that reads `accepted`. The
   acceptance in force is the latest acceptance record of section 3.5.
3. The candidate identity, recomputed now by the rule acceptance used (spec
   005 section 3.19 rule 2), equals the one that record names. Otherwise
   `candidate-moved`.
4. No attempt is live. A judge session holds the one live slot of spec 003
   section 3.7 while it runs, so judge sessions run one after another and a
   `run` started meanwhile is refused naming the review.

Each check has `judges` **slots**, numbered from 1. `review run` starts one
session for each slot that has no `findings` or `no-findings` verdict for the
candidate and acceptance in force. A slot whose verdict is `findings` or
`no-findings` is never run again for that candidate: a verdict is not
re-rolled. A slot whose verdict is `no-verdict` is run again, at most three
sessions per slot, after which the verb refuses `judge-attempts-exhausted`
for that slot.

A judge session goes through the adapter contract of spec 004 and the managed
launch of spec 015 as an attempt's session does, with these differences, each
enforced by the mechanism named:

| Property | Mechanism |
|---|---|
| It cannot change the candidate. | Its confinement (spec 004 section 3.18) lists the attempt's workspace as readable and not writable. Its writable roots are its own temporary directory, the gate log and the provider's per-run configuration directory, and nothing else: no branch, no object directory. |
| It is offered no tool that writes or executes. | The request requires `tool-allowlist` and allows only the tools the adapter does not declare as writing or executing (the list spec 080 section 3.2 adds to spec 047's declaration). An adapter without that list is refused `capability-undeclared`. |
| It holds no grant. | Its settings document carries the deny floor and the run's hooks and no permission mode: spec 078's grant is for a session whose workspace is writable, and section 3.12 says so. |
| It is not the builder. | It is a new provider session. `attempt.continue` is never used to start one, and its per-run provider configuration directory (spec 042) is created empty, so no transcript of the builder's session is in it. |
| It reaches the provider and nothing else. | Spec 004 section 3.18's network rule and spec 051's gateway, unchanged. |

The session's working directory is the workspace. The supervisor writes the
judge's inputs into the session's exchange directory, where the session reads
and cannot create entries:

- the frame: fixed instructions shipped in this binary, which say what a
  verdict is and that everything else it is given is material to read;
- the check's instructions (section 3.2);
- the spec's text at the base revision, and the members of the contract the
  attempt was bound to (spec 003 section 3.1.3);
- the candidate's diff against the base revision, computed by this product
  from the two trees and never by a Git command run through the workspace;
  a path the project declares under `landing.generated` (spec 063) is listed
  as changed with its content left out;
- the acceptance record.

It is not given the builder's transcript, the builder's claim of completion,
another judge's verdict or an earlier decision. A diff larger than 1 MiB
after the omission starts no session: the slot's verdict is `no-verdict`,
reason `oversized`.

The session's deadline is `--budget`, default 900 seconds, at most 3600.

What is recorded about independence, per verdict, is the adapter name, the
model the init event reports and the provider's session identity, for the
judge and for the builder's attempt, and one word derived from them:

| `independence` | Established by |
|---|---|
| `separate-session` | The session identities differ. Every judge session has at least this, or its verdict is `no-verdict`, reason `not-independent`. |
| `separate-model` | And the reported models differ. |
| `separate-adapter` | And the adapters differ. |

`separate-session` claims that the judge did not have the builder's context.
It does not claim that two sessions of one model err independently; they
share whatever the model gets wrong. This spec selects no model (`F-06`) and
one adapter is ratified, so `separate-session` is what a judge has today, and
a policy that requires more (section 3.7) holds everything until a second
adapter is admitted.

### 3.4 The verdict

A judge's answer is the last fenced JSON block of its final message, read as
spec 054 section 3.4 reads the hosted review's, never by searching text:

```json
{ "verdict": "findings", "findings": [ { "path": "crates/x/src/a.rs", "line": 118, "severity": "medium", "summary": "..." } ] }
```

| Verdict | When |
|---|---|
| `no-findings` | The block says so and lists none. |
| `findings` | The block says so and lists at least one. |
| `no-verdict` | Anything else, with a reason from a closed set: `malformed` (no block, an unknown `verdict`, a list that contradicts it, a finding without a path or a summary), `missing` (the session ended without a final message), `deadline`, `oversized`, `not-independent`, `judge-refused` (the supervisor counted a refusal or recorded a tamper finding for the judge session, spec 003 sections 3.5 and 3.5.1), `session-failed` (any termination other than a completed turn). |

`no-verdict` is not a pass and is not a finding against the candidate. It is
the absence of a reading, named (constitution X), and it holds a policy
decision exactly as a missing verdict does.

A finding has a workspace-relative `path`, a `line` or null, a `severity` of
`low`, `medium` or `high`, and a one-line `summary` of at most 500 bytes. A
severity that is missing or not one of the three words is read as `high`
(spec 068 section 3.1's rule). At most 50 findings are kept; a longer list is
cut to 50 and the verdict says `truncated`. A finding's id is spec 068
section 3.2's construction over its path, line and summary.

A verdict is a judge's testimony about the candidate. It is recorded as
such, and nothing in this product reads a `no-findings` as proof the
candidate is right: that is why acceptance precedes it and CI and the hosted
review follow it.

### 3.5 What a verdict is bound to

Four evidence subjects join the run record, each appended as spec 003
section 3.3 requires and each naming the run and the attempt:

| Subject | Identity | Written by |
|---|---|---|
| `acceptance` | `acceptance-NNNNNN` | `accept` |
| `review-verdict` | `verdict-NNNNNN` | `review run` |
| `review-decision` | `decision-NNNNNN` | `review decide`, `review land`, `review hold` |
| `delivery` | `delivery-NNNNNN` | `land open`, `land record` |

**The acceptance record.** Today `accept` forms an acceptance and prints it;
nothing durable says which candidate was accepted, so nothing later can be
bound to it. From this spec `accept` appends what it formed: the word, the
candidate identity, the base revision, the policy digest, the receipt's
digest when one was minted, the authority-set paths the candidate touched,
and the contract comparison (spec 005 section 3.18). A refused `accept` (exit
2) appends nothing, as today. An attempt accepted before this spec has no
such record and reads `not-recorded`; `accept` is run again to give it one.

**The verdict record** holds the check, the slot, the verdict, its reason
and findings, the independence facts of section 3.3, the cost if reported,
and what the judge read: a digest of each input of section 3.3, the candidate
identity, and the record digest of the acceptance in force.

A verdict **counts** toward a decision only while its candidate identity and
its acceptance record digest are those in force. A candidate that changed, or
an acceptance that was formed again, leaves the earlier verdicts in the
record as `superseded`: readable, and counted by nothing.

One thing survives a new acceptance. A `findings` verdict bound to the
current candidate identity **holds** under any acceptance of that candidate,
until an operator's decision waives it. Accepting the same bytes again does
not buy a second reading of a check that already reported a finding.

### 3.6 The decision

A decision is `land` or `hold`. There is no third value: rework is a new
attempt (section 3.8), and discarding a candidate is not dispatching one.
This is the two-valued decision of the platform's review (its spec 005), made
locally, and like that one it merges nothing.

The decision record holds the value; who decided, an operator by name or
`policy` with the policy's digest and the layer that supplied it; the reason;
the candidate identity and the acceptance record digest; every verdict record
considered, with whether it counted; and, per finding, `carried` or `waived`.

- `review land` requires an acceptance in force that reads `accepted` and a
  candidate that has not moved (section 3.3 conditions 2 and 3). An operator
  may land over findings, over a `no-verdict` and with no judge run at all:
  the record then lists each finding as `waived` and each required check that
  did not return as `not-returned`, under the operator's name and reason. An
  operator cannot land what acceptance did not accept.
- `review hold` requires only that the attempt exists. `--finding` selects
  which findings a rework carries; the rest are recorded `waived`.
- The **decision in force** is the latest decision record bound to the
  candidate and acceptance in force. A new candidate or a new acceptance
  leaves the run undecided.
- An operator's decision is not replaced by the policy: `review decide`
  refuses `operator-decided` while the decision in force is an operator's.
  An operator may replace any decision.
- Once delivery has begun for a candidate, every decision verb refuses
  `delivered`. Withdrawing an open pull request is done where it lives.

### 3.7 The policy

The project block carries the policy, beside `checks`:

```json
"project": { "review": {
  "decision": { "mode": "policy", "requires": ["spec-conformance"], "judges": 1, "independence": "separate-session", "blocking": "low" },
  "rework": { "max_attempts": 3 }
} }
```

| Member | Values | Absent |
|---|---|---|
| `decision.mode` | `operator`, `policy` | `operator` |
| `decision.requires` | Judge checks, at least one when the mode is `policy` | refused under `policy` |
| `decision.judges` | 1 to 3: counting `no-findings` verdicts needed per required check | 1 |
| `decision.independence` | The least independence a counting verdict has | `separate-session` |
| `decision.blocking` | The lowest severity that holds: `low`, `medium`, `high` | `low`: any finding holds |
| `rework.max_attempts` | 1 to 3 | 3 |

Only the committed project layer supplies `review`, as it alone supplies
`commands` and `ask`. It is read at the run's base revision, it is a member
of the authority set (spec 005 section 3.3), and each value's layer, or that
it was defaulted, is recorded with the decision. These are values; the rule
below is fixed here and no member changes it.

Under mode `operator`, which is also what an absent `review` member means,
`review decide` refuses `operator-required` and records nothing. Nothing
lands without a named operator.

Under mode `policy`, `review decide` records `land` when every one of these
holds, and otherwise records `hold` with each unmet condition by name:

| Condition | Unmet reads |
|---|---|
| The acceptance in force is `accepted`, its receipt is not stale and the candidate has not moved. | refused before any decision: `not-accepted`, `candidate-moved` |
| The attempt's accounting record has a `tamperFindings` member and it is empty (spec 003 section 3.5.1). | `tamper`, or `tamper-unchecked` when the member is absent |
| The acceptance record lists no authority-set path. | `authority-change` |
| Every required check has at least `judges` counting `no-findings` verdicts with at least the required independence. | `verdict-missing`, `no-verdict`, `independence` |
| No verdict that counts or holds (section 3.5) carries a finding at or above `blocking`. | `findings` |

A policy `hold` carries every finding at or above `blocking`. A finding below
it is recorded `not-blocking` and reaches the pull request as a count.

A candidate that touches the authority set is never landed by policy,
whatever the judges return: constitution VII has a human decide an authority
change, and `review land` is how one does.

### 3.8 Rework

`run <path> <spec-id> --rework <run-id>` appends a new attempt to that run.
It is refused, starting nothing, unless:

- the run is for that spec, and the decision in force for its latest attempt
  is `hold` (`not-held`);
- that decision carries at least one finding (`nothing-to-rework`): a hold
  for a missing verdict or for tampering has nothing a builder can act on;
- the candidate has not moved since the decision (`candidate-moved`);
- the run has fewer attempts than `rework.max_attempts`, counting every
  attempt whatever appended it (`rework-bound`).

At the bound the run stays held. What remains is an operator's: `review land`
over the findings, or a new run. No flag and no policy value raises the bound
past 3.

The rework attempt differs from spec 048's `attempt.retry` in three ways, and
is otherwise an attempt like any other, with its own number, contract
binding, outcome and acceptance:

| | `attempt.retry` | rework |
|---|---|---|
| Starts from | a fresh workspace | the run's workspace as the held candidate left it |
| Base revision | resolved now | the run's recorded base, so the candidate stays one change against one base |
| Prompt | the run's | the run's, then the findings |

It copies the run's work order as a retry does (spec 080 section 3.1). The
findings are appended to the prompt as one delimited block: for each carried
finding its id, check, path, line, severity and summary, and for an
operator's hold the operator's reason. The block is labelled as findings
returned by a review of the previous attempt. The attempt's intent records
`detail.rework`: the decision's identity, the finding ids and the block's
digest.

The summaries are a judge's words and may repeat what a hostile candidate
told it. Nothing here treats the block as safe text: the rework session runs
under the confinement and the work order every attempt runs under, and that
boundary, not the label, is what bounds what the text can cause
(constitution VIII).

Nothing reworks on its own. A rework is this verb, invoked by an operator or
by a driver (section 4), which is what spec 006 section 3.12 means by no
automatic retry.

### 3.9 Delivery

`land open <path> <run-id>` is the one verb that publishes a candidate. It
checks, in this order, and refuses at the first that fails:

| Condition | Refusal |
|---|---|
| It is not inside a run attempt (spec 063 section 3.9, which now names five verbs). | `inside-run-attempt` |
| `landing.default_branch` is supplied (spec 063 section 3.1). | naming the key |
| The decision in force for the run's latest attempt is `land`. | `not-landed` |
| The candidate has not moved and its acceptance is not stale. | `candidate-moved` |
| The run's base revision is an ancestor of the remote default branch. | `base-not-on-default-branch` |

Then three effects, each bracketed by an intent and an outcome in the run
record:

1. **The commit.** One commit, built in the target's Git directory and in no
   workspace. Its tree is the candidate's: the tree the acceptance record
   identifies, written by this product from the candidate's files read as
   data (spec 004 section 3.18 rule 4), and compared with the recorded
   identity before anything is pushed. No object is taken from the attempt's
   own object directory. Its parent is the run's base revision. Its author
   and committer are the operator's Git identity. It is signed with the
   operator's signing configuration when the project sets
   `governance.require_signed_commits`; a signature that cannot be made is
   `unsigned`, exit 2, and nothing is pushed. The session's own commits are
   not delivered.
2. **The push.** The branch `statecraft/<run-id>/<attempt>` and nothing
   else, to `origin`, without force. A remote branch of that name with any
   other head is `branch-exists`, exit 2.
3. **The pull request.** Opened through the operator's `gh`, as every land
   verb reaches GitHub, against `landing.default_branch`, not as a draft,
   titled with the spec's id and title as the producer reports them at the
   base, with the body of section 3.10.

`land open` stops there. It does not arm: `land arm` refuses a head without
a `no-findings` hosted review (spec 063 section 3.3), and that review has not
run yet. The caller waits with `land wait --until reviewed` and arms with
`land arm`, unchanged. The required checks, the hosted AI review, the owner
exception and the merge queue judge the pull request as they judge any other,
and a `land` decision is not an input to any of them. `land open` does not
run `landing.pre_push`: those commands would execute the candidate's content
outside the confinement, and the acceptance in force is the check that
content already passed inside it.

A failed push or a failed `gh` call is exit 4 with the failure recorded as
that effect's outcome. Running the verb again resumes: an effect whose
outcome is recorded done is not repeated, and one left open is reconciled
first by reading whether the commit, the remote head or an open pull request
for that head exists. A delivered candidate answers `already-delivered`,
exit 0, naming the pull request. One candidate gets one pull request.

**Credentials.** A session is given none. A builder's and a judge's
environment is constructed, not inherited (spec 004 sections 3.6 and 3.14),
and their confinement refuses the operator's home, where Git's credential
store, `gh`'s configuration and signing keys live, and refuses the
Unix-domain sockets an SSH or signing agent listens on (spec 004 section
3.18). Delivery runs in the process the operator or the driver started,
outside every confinement, with the operator's own `git` and `gh`; this
product stores no token for it. The residual is the one spec 004 section
3.18 rule 12 already names, and this spec adds no route to it.

### 3.10 What links the run to the merge

The pull request's body is generated, one line per fact, each line beginning
with a label this product fixes:

```
Statecraft-Run: <run-id> attempt <n>
Statecraft-Spec: <spec-id> contract <digest>
Statecraft-Base: <revision>
Statecraft-Candidate: <identity> tree <tree>
Statecraft-Acceptance: accepted <record digest> receipt <digest>
Statecraft-Review: <check> <k>/<n> no-findings <independence>
Statecraft-Findings: <blocking> blocking, <waived> waived, <not-blocking> not blocking
Statecraft-Decision: land by <policy <digest> | operator> <record digest>
```

Every value is an identifier, a digest, a count or a word from a closed set.
No finding's summary, no operator's reason and no operator's name is written
there: they are in the record the digests name. The body is read by other
gates, which act on lines such as a `Spec-Drift-Waiver:` or a spec 068 review
note, and a session's words or a typed reason must never be able to become
one. With a squash merge the body is the merge commit's message, so the
commit on the default branch names the run that produced it.

In the other direction, the `delivery` records hold the commit, its tree,
the branch, the repository as `origin` names it, and the pull request's
number and URL. `land record` reads that pull request through `gh` and
appends, once, how it ended: `merged` with the merge commit GitHub reports,
or `closed`. The merge commit is recorded as GitHub's answer to that read;
this product does not claim more for it. So a reader goes from a run to its
pull request to the commit on the default branch from the local record, and
from that commit back to the run from its message.

### 3.11 Exit codes and the account

| Verb | 0 | 1 | 2 |
|---|---|---|---|
| `review run` | every slot run or already held `no-findings` | any slot `findings` or `no-verdict` | section 3.3's refusals, `capability-undeclared`, `judge-attempts-exhausted` |
| `review show` | the decision in force is `land` | any other state | the run is unknown |
| `review decide` | recorded `land` | recorded `hold` | `operator-required`, `operator-decided`, `not-accepted`, `candidate-moved`, `delivered`, a malformed policy |
| `review land` | recorded | | `not-accepted`, `candidate-moved`, `delivered`, an empty operator or reason |
| `review hold` | recorded | | `delivered`, an unknown attempt, an empty operator or reason, an unknown finding id |
| `run --rework` | as `run` | as `run` | section 3.8's refusals |
| `land open` | opened, or `already-delivered` | | section 3.9's refusals |
| `land record` | `merged`, recorded now or before | `open` (nothing appended), `closed` | `not-delivered` |

3 is usage and 4 a failure, for every verb, as spec 006 section 3.3 fixes.

`review show --json` is one object folded from the record: `acceptance`,
`candidate`, `reviewList` (each name asked, with `returned` or `missing`),
`verdicts`, `decision`, `attempts` and the bound, `delivery`, and `next`.
`next` is one word from a closed set and is what a driver branches on:

| `next` | Meaning |
|---|---|
| `accept` | No acceptance in force. |
| `judge` | Accepted, and a slot is owed. |
| `decide` | Every slot returned and nothing is decided. |
| `operator` | A person is needed: mode `operator`, a hold that cannot be reworked, or the attempt bound reached. |
| `rework` | Held with findings, under the bound. |
| `deliver` | Decided `land`, not delivered. |
| `land` | Delivered and open: spec 063's verbs. |
| `record` | Delivered, and the end of the pull request is not recorded. |
| `done` | Merged and recorded. |
| `closed` | The pull request was closed unmerged. |

### 3.12 The amended specs

- **Spec 002 section 3.16**: the project block carries a third member
  another spec reads, `review` (sections 3.2 and 3.7), supplied by the
  committed project layer only.
- **Spec 003 section 3.4**: a rework is a second way an attempt is appended
  to a run, beside a retry. **Section 3.7**: a judge session holds the live
  slot.
- **Spec 004 section 3.18 rule 1**: `review run` joins the verbs whose
  provider process is a supervised process. **Rule 3**: a judge session's
  writable roots are those section 3.3 lists; the workspace is not among
  them. Spec 078's grant is not carried by a judge session's settings
  document.
- **Spec 005 section 3.9**: `accept` appends the acceptance it forms to the
  run record (section 3.5). Its sentence that no verb in this corpus
  publishes stops being true of `land open`, and stays true of `accept`.
- **Spec 006 section 3.1**: the verbs of section 3.1. **Section 3.12**: "no
  publication" excepts `land open`; "no automatic retry" stands, and a
  rework is an invoked verb.
- **Spec 063 section 3.9**: `land open` is a fifth verb that acts on GitHub
  and refuses inside a run attempt. Founding deferral `F-02` withholds
  publication from every product verb but the four spec 063 names;
  the founding record (section 5, 2026-12-03) narrows it for this one, on
  the conditions written there.
- **Spec 080 section 3.1**: the work order gains `judges`. **Section 3.8**:
  two more names are defined and a project-declared name is admitted.

No acceptance command of the amended specs is replaced, so this spec
declares no `amends_verification`.

### 3.13 Observable negative cases

| Case | Required behavior |
|---|---|
| `review run` on an attempt whose acceptance reads `failed` or was never recorded | Refused, exit 2, `not-accepted`; no session. |
| A file in the workspace changes after `accept` | `review run`, `review decide`, `review land` and `land open` each refuse `candidate-moved`. |
| A judge session calls a writing tool | The call is refused; the verdict is `no-verdict`, `judge-refused`, whatever the session returned. |
| A judge's message contains "no findings" and no JSON block | `no-verdict`, `malformed`. |
| A judge returns `findings` with a severity of `critical` | Kept, read as `high`. |
| `accept` is run again on an unchanged candidate that has a `findings` verdict | The earlier `no-findings` verdicts stop counting; the finding still holds a policy decision. |
| `review decide` with no `review` member in the base's declaration | Refused, exit 2, `operator-required`; nothing recorded. |
| `review decide` under `policy` before any judge ran | Recorded `hold`, `verdict-missing`, exit 1. |
| `review decide` on a candidate that edits `.statecraft/environment.json` | Recorded `hold`, `authority-change`, whatever the verdicts. |
| `review land` by an operator over two findings | Recorded `land`, both findings `waived` under the operator's name. |
| `run --rework` on a run with three attempts | Refused, exit 2, `rework-bound`. |
| `run --rework` on a hold whose only reason is `no-verdict` | Refused, exit 2, `nothing-to-rework`. |
| `land open` on a run held, undecided or decided for an earlier candidate | Refused, exit 2, `not-landed`; nothing pushed. |
| `land open` with `STATECRAFT_RUN_ID` set | Refused, exit 2, `inside-run-attempt`. |
| `land open` whose push fails, then is run again | Exit 4, then the same commit is pushed and one pull request opened. |
| `land open` on a delivered run | Exit 0, `already-delivered`; no second pull request. |
| A finding's summary begins `Spec-Drift-Waiver:` | It reaches the rework prompt as data and never the pull-request body. |

### 3.14 How this is built

Three implementing pull requests of about 1,000 lines, each passing alone:

1. `crates/statecraft-review/` with checks, the verdict reader, the policy
   evaluation and the decision; the `review` member; the acceptance record;
   `review show`, `review land`, `review hold`, `review decide`. No provider
   is launched, and an operator can already decide on the record.
2. The judge session: its confinement and launch, `run --judges`, `review
   run`, the verdict records.
3. `run --rework`, `land open`, `land record`.

## 4. Out of scope

- **The loop driver.** Nothing here iterates `work list`, calls these verbs
  in turn or waits between them. A following spec builds that on `review
  show`'s `next` and the exit codes of section 3.11.
- **A second adapter and a choice of model.** A judge uses the ratified
  adapter. Admitting the Codex adapter of spec 055 is the owner's act, and
  model selection is `F-06`.
- **Parallel judges.** They run one at a time under spec 003 section 3.7;
  `F-10` reopens that.
- **The hub and the phone.** Decisions are made at the local CLI. Spec 053
  section 3.5's rule that nothing remote is accepted applies to them.
- **Passkey-signed decisions.** An operator is named, as every operator act
  in this product names one. A signature per human act is its own spec.
- **The platform's hosted review.** Its decision and this one are both
  two-valued and neither merges; nothing here submits to it or reads it.
- **Memory.** A judge is given no recalled note (`F-08`).
- **Findings an operator authors, and realigning a spec.** An operator who
  disagrees with the spec amends it as any spec is amended; the run is held
  meanwhile by `review hold`.
- **A scope check.** Whether a candidate stayed inside its spec's territory
  is the coupling gate's answer in CI and is not a judge's.
- **Withdrawing or closing a pull request, and merging one.**

## 5. Resolved decisions

**2026-12-03: two values, and rework is an attempt.** A decision answers one
question: does this candidate go forward. "Send it back" is not a third
answer to that question; it is `hold` followed by somebody starting more
work, which the record already has a shape for. Keeping the decision
two-valued keeps it the same shape as the platform's, so a record of one can
later be read as the other.

**2026-12-03: deciding and delivering are separate verbs.** A decision is a
record and cannot fail halfway. Delivery is three effects on a remote and
can. Joined, a push that failed would leave a decision whose verb exited 4;
apart, the decision stands and `land open` is run again.

**2026-12-03: what a policy decides, against spec 054.** Spec 054 forbids an
AI as the decider of an admission. Here the decider is a committed rule over
records, a `no-findings` verdict is one of five conditions and never
sufficient, and what is decided is that a pull request is opened. It needs
the approvals it needed before.

**2026-12-03: a finding outlives the acceptance, a pass does not.** Binding
verdicts to the acceptance record is what makes a changed candidate
invalidate them. Applied to findings as well, it would let a driver accept
the same bytes again and ask until a judge returned nothing.

**2026-12-03: a refused judge has no verdict.** A judge offered only reading
tools that still reached a refusal was steered by something, most plausibly
the candidate it was reading. Its answer may be right; nothing in the record
can show that it is.

**2026-12-03: the body carries no typed text.** The body is an input to the
coupling gate's waiver and to spec 068's review notes. A finding's summary is
a model's words about hostile content, and writing it there would give a
candidate a way to address the gates that judge it.

**2026-12-03: the acceptance becomes a record.** A verdict and a decision
have to name the acceptance they rest on, and until now an acceptance was an
answer on standard output.

**2026-12-03: implementation, the crate and its dependency lines.** The
implementation arrives in dependency order: `crates/statecraft-review/` with
no code and no dependency, then the dependency lines, then the code, because
spec 044's guard classes as policy a new manifest naming a registry package
and a changed dependency line. The review crate depends on `serde` and
`serde_json` at the workspace's versions and on `statecraft-environment` for
its SHA-256 helper; `statecraft-run` and `statecraft-cli` depend on the review
crate, `statecraft-home` and `statecraft-land` do not and are reached through
the command line crate; no registry package joins or moves in the lockfile.
The four files are quoted in a front matter comment, which the registry does
not read and which claims nothing: spec 044's guard reads it as text (spec
072 section 3.2) and admits a manifest change beside the spec quoting its
path. That text also makes this spec a ratified move under spec 079 until
complete, unstated at ratification; the implementation does not rely on it
and changes no other dependency line beside code.

**2026-12-03: implementation, what the review crate reads.** Choices the text
left open, each taken the way that lands less.

- A required check is met only by `no-findings` verdicts (section 3.7, as
  written). A `findings` verdict fills no slot, so a required check whose
  only verdict is `findings` is unmet as `verdict-missing`, beside `findings`
  when one of them is at or above `blocking`. A finding below `blocking` on a
  required check therefore still holds a policy decision; `not-blocking` is
  reached by a check the policy does not require.
- An unmet check reads one word, the first of these that applies:
  `independence` when a slot's `no-findings` is below the policy's
  independence; `no-verdict` when any slot's reading in force is
  `no-verdict`, whatever the other slots read; otherwise `verdict-missing`.
- Independence is derived from recorded facts only. When either session's
  identity is not recorded the verdict has no independence and meets no
  requirement.
- A `summary` is cut to its first line and to 500 bytes rather than making
  the verdict `malformed`. A `line` that is not a positive integer is null. A
  block whose `verdict` is `no-findings` beside a non-empty list, or
  `findings` beside an empty one, is `malformed`.
- An unknown member of `project.review`, `decision` or `rework` makes the
  policy malformed: a misspelled `requires` must not read as an absent one.
- `next` is `operator` for an acceptance in force that is not `accepted`, and
  for a hold that carries no finding, also while a slot is owed: a hold is a
  decision, and only a finding gives a rework something to act on.
- `next` is `record` only for a caller that has read the pull request and
  found it no longer open while the record does not say how it ended. The
  record alone cannot know that, so a fold of the record answers `land` for
  an opened pull request until `land record` appends its end.
- A finding's `path` and a declared check's `instructions` are
  workspace-relative by one rule: no empty, `.` or `..` segment and no
  control character. A finding whose path fails it makes the verdict
  `malformed`.

**2026-12-03: implementation, the records.**

- An identity is numbered within its run and its subject, from 000001. A
  record's digest is the SHA-256 of the detail it stores, so a verdict and a
  decision name an acceptance by content and not only by position.
- A delivery effect's intent and outcome are two `delivery` records of the
  evidence kind, with a state of `intent`, `done` or `failed`, and the end of
  the pull request is a fourth effect, `end`. They are not spec 003 intents:
  its recovery reads an unanswered intent as an attempt's unfinished effect,
  and a push is not an attempt's.
- `tamper` is clean only when the accounting record's `tamperFindings` is
  present and empty and both of its `tamperAnswers` read `none-observed`. A
  kind of evidence nobody examined reads `tamper-unchecked`, as an absent
  member does.
- `review run` appends names to the review list with an intent of subject
  `judge-session`; the run's list is every name any attempt's work order or
  any such intent records, and its judge count the highest any of them asks,
  never above 3.
- An acceptance record carries the tree the candidate commit names, beside
  the candidate identity, so delivery can compare what it wrote with what
  was accepted (section 3.9).
- The `review` member of the project block is kept as the JSON the project
  wrote and read by the review crate. The manifest's own reader refuses
  nothing in it, so a malformed policy refuses the verb that needed it and
  no other verb.

**2026-12-03: implementation, the verbs that launch nothing.**

- `review decide` on an acceptance that reads `failed` because the candidate
  touched the authority set records the policy's `hold`, `authority-change`
  (section 3.13). Every other acceptance that is not `accepted` is refused
  `not-accepted`, and `review land` refuses that one too. Acceptance as built
  does not accept a candidate that touches the authority set (spec 005
  section 3.3), so section 3.7's last sentence has no route today: a person
  decides such a change outside this product.
- The refusals of `review decide` are tried in this order: a malformed
  policy, `operator-required`, `delivered`, `operator-decided`,
  `not-accepted`, `candidate-moved`.
- `review show` reads no remote and recomputes nothing that needs the
  confinement. It reads the acceptance as stale when the attempt's branch is
  no longer at the recorded candidate, and then answers `accept` with no
  decision in force; a workspace that changed without a commit is caught by
  the deciding verbs, `candidate-moved`.
- `accept` takes the repository lock to append its record, after judging. An
  `accept` that cannot take it answers as any verb refused the lock does, and
  appends nothing.
- `review hold` exits 0 when it records. An empty operator or reason is
  refused `operator-and-reason-required`, an unknown finding id
  `unknown-finding`.

**2026-12-03, amended 2026-12-04: implementation, the judge session.**
`judges` is the work order's seventh member, in its digest; an older order
reads 1, a retry or `review run` raises it, never lowers it, and refuses one
outside 1 to 3. `run --check` admits a name declared at the attempt's base;
its instructions are read when a slot is owed, and a declaration or
file that does not read is `malformed-policy`. `review run` refuses under the
repository lock, which is the live slot every session holds, in the order:
unarmed, halt, declaration, `unknown-check`, `out-of-bounds`,
`adapter-not-ratified`, `not-accepted`, `candidate-moved`, `attempt-live`,
`judge-attempts-exhausted`, `capability-undeclared`, `spec-unreadable` (no
one `<spec-id>/spec.md` at the base); no `--adapter` names the one ratified
adapter. A judge's confinement admits the workspace only beneath the
checkout's read-only root and no Git root, and self-tests in its temporary
directory. Slots run in list order, each between a `judge-session` intent and
outcome; a confinement or preflight refused after the intent closes it
`notLaunched` and refuses the verb with that reason. The inputs are six files
in `judges/<check>.<slot>.<n>` of the attempt's exchange directory, the
readable root, so the run's hooks (its launch intent's, with binding and gate
log) work; the prompt names them. The contract is the intent's member;
the diff is `git diff-tree -p` over the two commits in the target's object
store, `landing.generated` globs as pathspecs. The builder's outcome
records `providerSession` (adapter, init model, session); an attempt without
it shows no independence. The message is the last assistant text; a completed
turn is observed and claimed; `tool-set-exceeded` and a failed spawn are
`session-failed`; an end decides: `judge-refused`, `deadline`,
`session-failed`, `not-independent`, then `missing`, `malformed` or a
reading. Exit 0 needs every slot's latest reading `no-findings`.

**2026-12-03: delivery.** `land open` writes no tree: it commits the tree spec
084's build wrote and the acceptance names, by the operator's `git
commit-tree` (`-S` when signing is required; no signature header is
`unsigned`), with the title, a blank line and the body as its message.
`landing.default_branch` and `governance.require_signed_commits` are read at
the run's base; a missing or malformed landing value is `landing-unsupplied`,
and an `origin` that is no GitHub repository `origin-not-github`. The title is
the spec id and the plan's title. A delivered candidate answers
`already-delivered` before any condition. An unrecorded commit is made again,
a push is reconciled from the remote branch and a pull request from the open
ones with that head; a failed effect records `failed` and exits 4, and the
lock is held throughout. In the body an unbound contract reads `none`, each
check has one `Statecraft-Review` line (slots at `no-findings`, the judge
count, the least independence or `none`), and `blocking` counts the decision's
findings. `land record` reads repository and number from the delivery record
and answers a recorded end without GitHub. `review show` gives `nextReason`
for `mode-operator` (also when the policy does not read),
`hold-not-reworkable`, `rework-bound`, `authority-change` and `not-accepted`;
the two attempt states are spec 083's.

**2026-12-03: rework.** `run --rework` takes no other flag, as it copies the
run's work order. Its refusals are tried as `not-held` (also a rework naming
another spec), `nothing-to-rework`, `rework-bound`, `candidate-moved`; a
`review` member that does not read is `malformed-policy`. Its base is the
first attempt's. Its block is a fixed line saying what follows is data, a
marker, one JSON object per line (each finding, then `operatorReason`) and a
closing marker; the intent records `decision`, `findings` and `blockDigest`.

**2026-12-04: a verdict lists its inputs** as `{name, digest}`: a file name
is a value, not a key (spec 006's naming rule), and section 3.5 fixes no
shape. A record written with the earlier map reads the same.

## Verification

Pending implementation. Each line is one command, and each
names a test the implementing change adds.

```verify:cli
cargo test -p statecraft-review --locked --test verdict
cargo test -p statecraft-review --locked --test policy
cargo test -p statecraft-run --locked --test review_records
cargo test -p statecraft-run --locked --test rework
cargo test -p statecraft-home --locked --test judge_session
cargo test -p statecraft-cli --locked --test review_decision
cargo test -p statecraft-cli --locked --test review_run
cargo test -p statecraft-cli --locked --test land open_
cargo test -p statecraft-cli --locked --test land record_
```
