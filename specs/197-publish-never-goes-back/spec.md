---
id: "197-publish-never-goes-back"
title: "project specs answers how a checkout's head stands to a commit, so that the publisher never publishes an older one and reads the corpus only when it moved"
status: approved
implementation: in-progress
created: "2026-12-25"
summary: >
  Spec 129 says the publisher never publishes a commit that is an ancestor of
  the one it last published for a repository. It reads only this binary's
  --json answers, and none says how two commits stand. This spec gives project
  specs one optional operand that does, says which answers publish, and lets
  the verb leave the corpus unread when the head is the commit named.
amends:
  - "129-inbox-publisher"
  - "192-corpus-at-head"
extends:
  # Section 2: the operand of the verb, and the publisher's read of it.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "121-host-mode-and-hub-login"
  - "129-inbox-publisher"
  - "192-corpus-at-head"
obligations:
  - id: "R-1"
    kind: requirement
    text: "project specs --against <commit> also answers how the head commit stands to that commit, as one of same, descendant, ancestor, unrelated and unknown."
    anchor: "3-1-the-operand"
  - id: "R-2"
    kind: requirement
    text: "Spec 129's publisher publishes no ratify item, ready set or lifecycle line from a checkout whose head is an ancestor of the commit it last published for that repository, nor from one where that cannot be told, and closes no item from either."
    anchor: "3-2-what-the-publisher-does"
  - id: "R-3"
    kind: requirement
    text: "When the head is the commit named and the tracked tree is clean, project specs answers specs absent, unchanged, and runs no spec-spine and reads no spec file; the publisher then keeps what it published, resolving and withdrawing nothing."
    anchor: "3-1-the-operand"
  - id: "I-1"
    kind: invariant
    text: "Without the operand, project specs answers as spec 192 has it; with it, the verb still appends no record, writes no file, fetches nothing and contacts no host."
    anchor: "3-1-the-operand"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.3's tables gives the answer that row names."
    anchor: "3-3-scenarios"
    inputs:
      - "specs/192-corpus-at-head/spec.md"
      - "specs/129-inbox-publisher/spec.md"
---

# 197: The publisher never goes back

## 1. Purpose

Spec 129 section 3.3 rule 3: "The publisher never publishes a commit that is an
ancestor of the commit it last published for that repository." Section 3.8
there names the refusal, `commit-regressed`. The publisher reads only this
binary's `--json` answers (R-1 there), and spec 192's `project specs` answers a
checkout's `head` and `defaultHead` alone. Two commit ids do not say which came
first, so the rule cannot be kept.

It matters when one repository is checked out twice on a host and one checkout
was fetched later, and when a default branch is moved back.

The publisher also asks every cycle, 15 seconds by default, since a head can
move with no record appended. Reading the whole corpus each time is most of
the work, and nearly always gives what the last read gave.

## 2. Territory

`project specs` in `crates/statecraft-cli/` and the publisher's read of it in
`crates/statecraft-host/`. This spec claims no unit of its own; the
implementing change declares an `extends` edge on each crate.

## 3. Behavior

### 3.1 The operand

```
statecraft-cli project specs <path> [--against <commit>] [--json]
```

`<commit>` is a full commit id, 40 or 64 lowercase hexadecimal digits; anything
else is a usage error, exit 3. With the operand the answer has one more member,
`against`: `{ "commit", "head" }`, the commit given and one of these words.

| `head` | When |
|---|---|
| `same` | the two are one commit |
| `descendant` | the commit given is an ancestor of the checkout's head |
| `ancestor` | the checkout's head is an ancestor of the commit given |
| `unrelated` | neither is an ancestor of the other |
| `unknown` | the repository does not hold the commit given; or it is a shallow clone, and neither is found to be an ancestor of the other |

1. It is about the same `head` the answer names, and is given whether or not
   `specs` is a list.
2. When the word is `same` and `clean` is `true`, `specs` is
   `{ "absent": "unchanged" }`: the verb runs no spec-spine and reads no spec
   file. A tree that is not clean is `tree-not-clean`, as spec 192 section 3.2
   has it, and the head and the tree are read again before the answer, so one
   that moved meanwhile is `head-moved`.
3. Without the operand the answer is spec 192's, with no `against` member.

### 3.2 What the publisher does

This adds a condition to spec 192 section 3.3 rule 1. The publisher gives
`--against` the commit it last published for the repository, from whichever
registered checkout of this host.

| Answer | The publisher |
|---|---|
| any word, where `defaultHead` is not `head`, or `specs` is absent for another reason than `unchanged` | publishes nothing from this checkout; `host status` says `checkout-not-at-head`, as spec 192 section 3.3 rule 1 has it, and no word below |
| `same`, with `specs` `unchanged` | keeps what it published: sends nothing, and resolves and withdraws nothing |
| `descendant`, `unrelated`, with `specs` a list | publishes |
| `ancestor` | publishes no `ratify` item, ready set or lifecycle line from this checkout; `host status` says `commit-regressed` |
| `unknown` | the same, and `host status` says `commit-unknown` |

1. An item already open stays open under every row but the one that publishes:
   nothing is resolved or withdrawn from a corpus that was not
   read, or from a checkout that may not publish.
2. A commit is the one last published once the hub has answered every entry
   read at it. A refusal of the entry (spec 129 section 3.8, `422`) is an
   answer: it is recorded there and the commit counts. A lost answer, `429`
   and `5xx` are none; until one comes, the publisher names the commit before
   it, so that what is still owed is read again.
3. With no commit published yet, or a ledger lost or rebuilt, it gives no
   operand and reads in full.
4. A replay (spec 129 section 3.5) sends the current ready set and drafts
   again. When its answer is `unchanged`, the publisher asks once more without
   the operand and takes that answer only if it names the same `head`.
5. *Getting out of `commit-regressed` and `commit-unknown`.* A checkout that is
   behind goes on once it is fetched and moved on. Two cases do not end so: a
   default branch moved back for good, where every checkout answers `ancestor`
   until the branch passes the old commit or forks from it; and a commit that
   is gone from `origin`, as after a force push, which no fetch brings back.
   For either, a person stops the worker, deletes this host's
   ledger of each checkout of that repository, and starts it again. The file is
   `~/.statecraft-host/publish/<origin digest>/<root digest>.json`, the second
   digest the SHA-256 of the checkout's registered path. Nothing is left open
   for good by this:
   - the replay that follows reads back every open item this host published
     (spec 129 section 3.5 step 3), `ratify` items included;
   - it reads the corpus in full and places each `ratify` item by its spec id,
     so one that is no longer a draft is resolved and one whose spec is gone is
     withdrawn, whatever digest it was opened under;
   - run items are derived again from the record, as in every replay;
   - a read of the hub's list that fails or is incomplete leaves items open
     until a later replay, as spec 129 has it.
6. *What `host status` says.* A `commit-regressed` or `commit-unknown` refusal
   (spec 129 section 3.8) has one more member, `ledger`, the path of that file.
   It is for the person at the host and never leaves it: no publish, moved line
   or heartbeat carries it, since spec 129 section 3.4 bars paths from what is
   sent.

### 3.3 Scenarios

| `--against` | Answer |
|---|---|
| the head itself; its parent; its child | `same`; `descendant`; `ancestor` |
| the head itself, on a clean tree | `specs` absent, `unchanged`; no spec-spine is run |
| the head itself, with a changed tracked file | `specs` absent, `tree-not-clean` |
| a commit on a branch that left this one earlier | `unrelated` |
| a commit the repository does not hold | `unknown` |
| in a shallow clone, two commits it holds without the history between them | `unknown` |
| a branch name, or a shortened id | usage, exit 3 |

| Given | The publisher |
|---|---|
| Two checkouts of one repository, the second behind the commit the first published | sends nothing from the second and closes nothing |
| A checkout that fetched and moved on | publishes the new commit |
| A head that did not move, with items open | sends nothing and closes nothing |
| A head that did not move, with a changed tracked file | sends nothing and closes nothing, `checkout-not-at-head` |
| A head that moves while it is read, `head-moved` | the same; the next cycle reads it again |
| A publish of a commit that a lost answer cut short | reads the corpus again and sends the rest |
| A draft the hub refuses `422`, all else taken | names the refusal, and reads no corpus until the head moves |
| A ledger deleted while a `ratify` item is open for a spec since approved, and for one since removed | resolves the first and withdraws the second |
| A default branch that was rewritten, both commits still held | publishes the new head |
| A default branch moved back to an older commit, both commits still held | sends nothing and closes nothing, `commit-regressed`; once the ledgers are deleted, publishes the older commit |

## 4. Out of scope

- Two hosts that publish one repository, which is the hub's to order (platform
  spec 011 B-11).
- Fetching, and any judgement of how old a checkout is.
- The order of run items, which cite records and not commits.

## 5. Resolved decisions

**2026-12-25: closed words, not a boolean.** Spec 129 forbids an ancestor and
nothing else. A rewritten default branch is `unrelated`, and it is what the
repository now holds.

**2026-12-25: a shallow clone answers `unknown`.** It can hold both commits and
not the history between them, so `unrelated` there would be a guess.

**2026-12-25: the period stays spec 129's.** An unchanged checkout costs almost
nothing to ask about, so the corpus needs no slower period of its own.

**2026-12-25 (owner's decision, "197: publish nothing"): an `unknown` commit
publishes nothing**, and `host status` says `commit-unknown`, as section 3 has
it. The commit may be newer, and spec 129 says an older one is never published.
Not chosen: publishing as for `unrelated`, where a checkout that is behind could
publish an older ready set and older drafts over newer ones. Cost: a checkout
that cannot see the published commit stays silent until it is fetched, and after
a force push that removed the commit, until a person deletes the ledgers
(section 3.2 rule 5).

## 6. Open for the owner

Nothing is open.

## Verification

```verify:cli
cargo test -p statecraft-cli --locked --test project_specs
cargo test -p statecraft-host --locked --test publish corpus
```
