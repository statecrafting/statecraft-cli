---
id: "187-delivered-commit-binding"
title: "A decision on a candidate counts for a pull request only where the gate proves from Git that its head carries that candidate"
status: approved
implementation: pending
created: "2026-12-22"
summary: >
  A review decision names the candidate, and the commit on the pull request is
  another one that no cell has registered. This draft lists the commits, then
  five ways to tie them together, and takes the one the owner chose: a gate in the repository's own CI recomputes the candidate, the
  delivered commit's tree and the completion commit from Git. The cell records
  nothing new. The check is not built before the platform has a read-only
  identity for CI.
amends:
  - "082-judges-and-decision"
depends_on:
  - "038-hosted-client"
  - "082-judges-and-decision"
  - "084-the-run-commits-the-candidate"
  - "085-delivery-completes-the-spec"
  - "087-rework-after-failed-delivery"
  - "134-delivery-completion-narrowed"
  - "170-admission-policy-v3"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Under the policy member of section 3.2, a hosted decision counts for a pull request head only when every row of section 3.3's table holds, each read from Git objects, from the verified bundle, or from the policy at the base; the first row that fails or cannot be read is named and the decision counts as none."
    anchor: "3-3-the-delivered-commit"
  - id: "R-2"
    kind: requirement
    text: "A completion commit is admitted only when recomputing it from the delivered commit, with the spec-spine release pinned at the fork point, gives exactly the head's tree, and `project.review.completion` is `delivery` at both the fork point and the pull request's base."
    anchor: "3-4-the-completion-commit"
  - id: "R-3"
    kind: requirement
    text: "The check's own program, the policy, the pinned root set, the cell, the repository id and the spec-spine pin are read at the pull request's base or its fork point, never from the head; the body's `Statecraft-Revision` and `Statecraft-Run` lines are used only to find what is then proved."
    anchor: "3-2-what-the-check-reads"
  - id: "I-1"
    kind: invariant
    text: "The check registers nothing, writes nothing to the cell, and approves, merges and comments nothing; a base without the policy member is judged as today."
    anchor: "3-6-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.7's table gives the result that row names, over a scratch repository and a fixture bundle."
    anchor: "3-7-scenarios"
    inputs:
      - "crates/statecraft-home/tests/setup_workflows.rs"
---

# 187: What ties a decision to the commit that merges

## 1. Purpose

### 1.1 The commits

One run makes up to four kinds of commit. Only the first is ever registered.

| | Candidate (084 section 3.3) | Delivered commit (082 section 3.9) | Redelivered commit (087 section 3.5) | Completion commit (085 section 3.4) |
|---|---|---|---|---|
| Tree | the workspace's bytes, T | T | the later attempt's candidate tree | the delivered tree, one `implementation:` line, derived files |
| Parent | the attempt's base, B | B | the head delivered before, which may be a completion commit | the delivered or redelivered commit |
| Author and committer | `statecraft <candidate@statecraft.invalid>`, dated as B | the operator's Git identity | as the delivered commit | as the delivered commit |
| Signature | none | the host's commit key where one exists (150 section 3.3), else Git's where the policy asks | same | same |
| Made by | the supervisor, when the attempt completes | `land open` | `land open` | `land open` |
| Judged by | acceptance, judges, the decision | nothing local; hosted review and required checks where it is the head | same | same; "not judged by the acceptance in force" (085 section 3.4) |
| Named in | the attempt's outcome, and `candidate` in the acceptance, verdict, decision and `delivery` records | the `delivery` record's commit effect: `commit`, `tree`, `parent`, `head` | same | the same record: `completion.commit`, `head` |
| Published | no: only `refs/statecraft/candidates/`, deleted with the workspace (090) | pushed | pushed | pushed |
| Registered | **yes** | **no** | **no** | **no** |

Read at `be2ea55b`: `candidate.rs` (`IDENTITY`, `message`, the build);
`delivery.rs` (`make_commit`, `commit_effect`, `redeliver`); `commit_key.rs`
(`delivery_commit_in`); `completion.rs` in `crates/statecraft-land/` and
`crates/statecraft-cli/`; and the only two callers that register, `submit` and
`submit_records` in `hosted.rs`. Spec 154's R-13, on a branch when this was
written, says outright that a commit `land open` makes is never registered.

What each pair shares:

- **Candidate and delivered commit:** the tree and, on a first delivery, the
  parent. So the same change on the same base. Author, date, message and
  signature differ, so the commit ids differ always.
- **Candidate and redelivered commit:** the tree only.
- **Delivered and completion commit:** all but one line of one spec file and
  the paths under the derived directory. Not the tree.
- **Any of them and the default branch:** a squash merge makes yet another
  commit, on whatever base the queue has.

### 1.2 The gap

A decision names a registered revision, so the candidate. The pull request's
head is never that commit. `make_commit` compares the trees before and after
it commits, on the host. Nothing off the host compares them, and the cell
cannot: it holds no Git objects (platform 005 B-3). The body's
`Statecraft-Candidate` line is the host's text.

**The gap does not depend on delegation.** A person's decision has the same
revision and the same missing step. A delegated run makes it matter more: the
host that states which tree it delivered is the one whose agent wrote it.

**It is latent today.** No gate reads a decision bundle. `hosted decision` (038
section 3.6) is an operator's verb, and `scripts/statecraft/ci-gate.sh` knows
the owner's signed exception and the recorded review only. The gap opens on
the day a gate first counts a hosted decision. That gate needs this rule.

### 1.3 What was measured

Read-only, on 2026-12-22, with real runs of this repository:

- **The candidate commit can be recomputed.** Its identity, date, message and
  parent are fixed by 084, so run id, attempt, tree and base give its id. All
  five candidates still referenced here recomputed to the same id. A gate can
  therefore prove a registered commit id without ever seeing that commit.
- **The completion commit can be recomputed.** For run `091-provider-qualify`
  attempt 4, the delivered commit `c6fd3481` holds the candidate's tree on the
  candidate's base, and the edit plus `compile` and `index` with spec-spine
  0.32.0 gave the completion commit's tree exactly (`c311f508`), once
  `build-meta.json`, which holds a clock and is ignored by Git, was left out.
- **The same pull request (#535) would not have counted when it merged.** Its
  merged head has the delivery rebuilt on a later base and three more commits.
  It is the only pull request on `main` whose message names a candidate. The
  rule below is strict against a habit this repository has.
- **Freshness is not equality.** With a stray file and a stray directory added
  under the derived directory, `spec-spine check`, `index check`, `compile` and
  `index` all passed and left both in place.

## 2. Territory

No unit is claimed. Under the default the implementing change would extend the
rendered gate (`crates/statecraft-home/`, spec 134's `ci-gate.sh`) and add the
check to this product's CLI. A draft declares no edge for either. The default
amends spec 082 in one point: section 3.10's body gains the line of section
3.2. Under option (d) it would amend 082, 085 and 087 in substance.

## 3. Behavior

Section 6 items 1 to 5 are answered (section 5), and the rules below follow the
answers.

### 3.1 The options

| | How | Cost | What a dishonest host can still do |
|---|---|---|---|
| (a) Trees, on delivery's word | The decision is over T; `land open` proves the delivered tree is T, as it does today | Nothing to build | Everything: the proof is its own record. Nobody but a holder of the repository can compare trees, and the completion commit's tree is not T |
| (b) Register the later commits | The delivered commit is registered on B; the completion commit on the delivered commit, its true parent (naming the candidate as its base would be false to Git) | Reverses 154 R-13; 038 section 3.5 rule 1 has no receipt for them; the gate must let a decision on one revision count for its child, which platform 005 B-6 refuses in words | State any tree and base: the cell cannot check either. So (c)'s check is needed anyway |
| **(c) The gate proves it from Git** (chosen) | The repository's CI, which has the objects, recomputes and compares at the exact head | A gate revision, a released verifier, a way to read the bundle in CI (item 4), and a strict rule against later fixes | Section 3.5 |
| (d) Build first, decide after | `land open`'s commits are made before the decision; the decision is over the exact head | Changes 082 (the message names a decision not yet made), 085 (completes only after a `land`), 087 and 154 R-13. A completion head's tree is not the accepted tree, so 170 counts a delegated decision on it as none (`acceptance-tree-mismatch`) | Less than under (c): the gate compares one id. The squash commit is still another commit |
| (e) A signed delivery record | The host signs "this head carries that revision", as 134 section 3.6 foresees | A key and a format | Sign a false statement: the signer is the party in doubt. It says who, not what |

(c) is recommended because it is the only one whose proof does not rest on the
host's word and needs no change to the cell or to what a decision names.

### 3.2 What the check reads

A policy member at the base turns the check on; absent, nothing changes. The
**fork point** F is the merge base of the pull request's base and its head, as
in 134 section 3.2.

| Input | From |
|---|---|
| The check itself | an exact released version of this product, pinned by the policy at the base. Never built from the head, in this repository too |
| Cell, repository id, root set pin, admission policy digest | the policy at the base |
| spec-spine for section 3.4 | the version pinned by `spec-spine.toml` at F. Today's gate installs the pin of the checked-out tree (`install-spec-spine.sh`), so this part is new |
| The revision to look up | a new body line, `Statecraft-Revision: <id>`; host text, a pointer only |
| Run id and attempt | the body's `Statecraft-Run` line; also a pointer only |
| The commits | Git, at the head the event names |

The bundle is verified as 038 section 3.6 does, against the pinned root set.
It must verify, name the pinned repository id, and reproduce an admission of
`admit` under the pinned policy. A bundle that fails is no decision. The step
that holds a cell credential runs nothing from the head. The step that runs
spec-spine over the head's tree holds no credential.

### 3.3 The delivered commit

D is the head when the head's tree is the registered tree, and otherwise the
head's only parent, with the head then judged by section 3.4.

| Must hold | Else the decision counts as none, with |
|---|---|
| The revision's `tree` and `base` are not `null`, and both formats and the commit's are the repository's object format | `revision-incomplete` |
| Every commit from F to the head has exactly one parent | `not-linear` |
| The registered `base` is F | `other-base` |
| D's tree is the registered `tree` | `other-tree` |
| The candidate recomputed from the run, attempt, registered tree and F has the registered commit id | `other-candidate` |
| D's parent is F; or it is not, and the base's policy declares the squash merge method | `intermediate-commits` |
| Nothing follows D but one commit that section 3.4 admits | `unexpected-commits` |

**Why the base must be F.** The same tree on another base is another change:
it silently undoes what lies between the two bases.

**A redelivery.** Its parent is the head delivered before. A gate cannot learn
that head without trusting the host: earlier attempts may never have been
registered, and the only record is the host's. So the check does not claim to.
It names the commits between F and D as covered by no decision, and accepts
them only where a squash means that D's tree alone lands. The registered base
of a later attempt is still F, since 087 builds a rework on the same base.

### 3.4 The completion commit

The head is admitted after D when all of these hold:

1. `project.review.completion` is `delivery` at F, where `land open` reads it,
   and at the pull request's base, where `ci-gate.sh` does. That committed
   policy authorizes the commit. **The decision does not cover it.**
2. It has 134 section 3.2's shape.
3. **It is recomputed.** From D's tree: the one line edited, then `compile` and
   `index` by the release pinned at F, without network, with the ignore rules
   of F's tree. The resulting tree is the head's tree. Checking paths alone
   would admit any content under the derived directory, and a freshness check
   would admit a stray file (section 1.3).

Failure is `completion-not-reproduced`, or `completion-not-delegated` for
rule 1. Spec 085's other conditions, a whole suite run and a `land` on record,
are on the host only. The check does not see them and says so.

### 3.5 What it does not prove

With the default in place a dishonest host **cannot** make a decision count for
a tree, base or candidate commit other than the registered ones. It **can**:

- have shown the reviewer something else than T. The cell holds no objects, so
  what a reviewer looked at is as good as where they fetched it;
- have registered false evidence about T. That is 170's subject, not this one's;
- imitate the completion commit without a complete suite. It then claims a
  finished spec, and adds no code;
- put anything in a redelivery's earlier commits. It stays in the pull
  request's history and, under a squash, not on the default branch;
- write any author, or be another person with the repository's push right. The
  check proves content, not who pushed it.

It also does not prove:

- **The merge result.** On a moved `main` the merged tree is one nobody
  decided on, as today. In the merge queue the check reads the bundle again and
  relies on the pull request's recorded result at the exact head, as 134
  section 3.4 does.
- **A later withdrawal.** A decision reversed after the last read is not seen.
- **An altered workflow.** On `pull_request` the workflow file is the pull
  request's own. An edit to it is an authority change, as today.
- **More than the object format does.** Equality of ids is as strong as SHA-1
  or SHA-256.

### 3.6 What does not change

What `land open` builds and pushes, except for one body line; the `delivery`
record; what is registered, so 154 R-13 stands; the bundle; the owner's signed
exception. The check adds one condition to the gate. It authorizes no merge.
Pushing a fix onto a delivered head stays possible: the decision then counts as
none, and a new attempt or a new decision is needed.

### 3.7 Scenarios

| Case | Required result |
|---|---|
| First delivery, no completion | Counts |
| First delivery with the completion commit `land open` made | Counts |
| Redelivery, squash declared | Counts; the earlier commits are named |
| Redelivery, another merge method declared | `intermediate-commits` |
| Delivered commit rebased onto a later base | `other-base` |
| One byte changed in D | `other-tree` |
| A fix commit after D or after the completion commit | `unexpected-commits` |
| Registered commit id is not the recomputed candidate | `other-candidate` |
| Registered `tree` is `null` | `revision-incomplete` |
| Completion commit with a stray or altered derived file | `completion-not-reproduced` |
| Policy `delivery` at F, `owner` at the base | `completion-not-delegated` |
| The head raises the spec-spine pin or edits the check's policy | The base's or F's values are used |
| The body names another repository's revision, or none | No decision |

Where "no decision" is reported, the gate acts as for a missing decision.

## 4. Out of scope

Which pull requests need a hosted decision, and how many. How a delegated
decision comes to count (170). The merge itself. Any change to the platform.

## 5. Resolved decisions

**2026-12-23 (owner's decision, item 128, "XIII: identical tree counts"):
section 6 item 1, (a).** A decision may rest on another commit with the same
tree, under section 3's proof, for a person's decision and a delegated one
alike. Cost: a delivery rebased or fixed by hand loses its decision and is
decided again. Items 2 to 5 are not answered.

**2026-12-24 (owner's decision, "2 c, 3 a, 4 a, 5 a").** Item 2: the gate proves
the binding from Git, section 3.1's (c). Item 3: the committed completion
policy answers for the completion commit, with its content recomputed. Item 4:
CI reads the bundle from the cell with a read-only identity, and no gate is
built before the platform has one. Item 5: a redelivery counts only under a
declared squash, its earlier commits named. Costs: a rebased or repaired
delivery needs a new decision, a host's word that the suite was whole is
trusted, and the declared merge method is not read from GitHub.

## 6. Open for the owner

Nothing is open: items 1 to 5 are answered in section 5. The numbers are kept.

1. **May a decision rest on another commit with the same tree?** Answered:
   (a) (section 5). The text is kept, since items 2 to 5 rest on it. The
   platform's constitution XIII, frozen there as `revision-binding`, reads in
   full:

   > A review decision names the revision it was made about by content identity: the repository, the commit with its object format, and the tree where it is known. A later revision inherits nothing from an earlier decision; a decision read for another revision is `stale` or absent, never reused. A human review record is evidence that a person decided, and on its own it authorizes no external effect.

   It names the commit as well as the tree. The question is the same for a
   person's decision and a delegated one.
   - **(a) Yes, under section 3's proof.** The decision still names one
     revision, whose commit the gate recomputes. The gate says that the head
     carries that revision's content, not that the head was decided on.
     Consequence: (c) can be built. XIII gains a recorded reading, and so does
     platform 005 B-6, whose "inherits nothing" speaks of revisions and is
     silent on a commit never registered.
   - **(b) No, for anyone.** Consequence: only (d) is left. Every person's and
     every delegated decision must be made on the pull request's head, a
     completed spec needs a second look or a change to 170, and until (d) is
     built no hosted decision can count for a pull request `land open` made.
     A squash still lands a commit that no decision names.
   - **(c) Yes for a person's, no for a delegated one.** Consequence: two
     rules. A person's decision could count under (c); a delegated one counts
     for no pull request until (d) is built.

   *Recommendation:* (a). *Reason:* what was judged is the content on its base,
   and section 3.3 proves both; what differs is author, date, message and
   signature, and on a redelivery the parent.

2. **Which option of section 3.1?** Answered: (c). *Recommendation:* (c), if item 1 is (a);
   otherwise (d). *Reason:* section 3.1. *Consequence:* a rebased or repaired
   delivery loses its decision, as #535 would have.

3. **Who answers for the completion commit?** Answered: (a). (a) The committed completion
   policy, with the content recomputed; (b) the owner's signed exception every
   time; (c) no completion commit where a hosted decision is required, and the
   completion goes in its own pull request. *Recommendation:* (a). *Reason:*
   the owner's policy already authorizes that one commit, and nothing in it is
   free. *Consequence:* a spec can be marked complete on the host's word that
   the suite was whole. Under (c) it cannot, at the cost of a second pull
   request for each spec.

4. **How does CI get the bundle?** Answered: (a). (a) CI reads it from the cell with a
   read-only identity of its own. The platform has none: its spec 004 defers
   unattended service principals (G-09). (b) The host attaches the bundle and
   CI verifies it offline. *Recommendation:* (a), and no gate before it exists.
   *Reason:* a bundle proves what it holds, not that it is the latest. It is
   not signed as a whole, and nothing in it names a newer head, so under (b) a
   host can attach one from before a withdrawal, or cut the last entries off a
   current one. Tried on 2026-12-22 with this repository's reader: a bundle
   whose admission a later policy change had superseded passed once that entry
   was removed. *Consequence:* the check
   waits for the platform, which has drafted none of what it needs. Today
   the decision route asks for `submitter`, the role that also registers
   revisions and submits evidence, so a CI identity with it would not be
   read-only. The platform needs a role or a requirement that only reads this
   route, the route opened to a machine caller, and machine enrolment allowed
   (its spec 026). A credential in CI can be read by whoever can change the
   workflow on a branch, so it must open this one route only. The bundle
   holds more than the decision: every entry of the repository's scope from
   the registration to the head, with who registered and who decided. Whoever
   can read CI's copy sees that too.

5. **Is a redelivery accepted?** Answered: (a). (a) Only under a declared squash, its earlier
   commits named; (b) never, so a reworked run needs a new pull request; (c)
   only if every earlier delivered tree is registered too. *Recommendation:*
   (a). *Reason:* only D's tree lands. *Consequence:* the check trusts the
   declared merge method, which it does not read from GitHub.

## Verification

```verify:cli
cargo test -p statecraft-home --locked --test setup_workflows decision_binding_
```
