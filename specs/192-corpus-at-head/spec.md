---
id: "192-corpus-at-head"
title: "project specs answers a checkout's state and every spec at its head commit, each with its status and its file's digest"
status: approved
implementation: in-progress
created: "2026-12-23"
summary: >
  Spec 129's ratify items and its two repository snapshots need two reads
  that no verb gives: where a checkout stands against its default branch, and
  every spec of its corpus with its lifecycle and the digest of its file. This
  spec adds one read-only verb, project specs, that answers both at one
  commit, and says how spec 129 reads it.
amends:
  - "129-inbox-publisher"
extends:
  # The verb, its tests, and the report it shares with `work list`.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The publisher's reads of it, and the form of what it sends.
  - { spec: "121-host-mode-and-hub-login", unit: { kind: directory, path: "crates/statecraft-host/" }, nature: additive }
  - { spec: "038-hosted-client", unit: { kind: directory, path: "crates/statecraft-hosted/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "006-command-surface"
  - "038-hosted-client"
  - "121-host-mode-and-hub-login"
  - "129-inbox-publisher"
obligations:
  - id: "R-1"
    kind: requirement
    text: "project specs <path> answers, for a registered repository, the head commit, the default branch's remote-tracking head, whether the tracked tree is clean, and every spec of the corpus at the head commit with its status, its implementation, whether it is ready and the SHA-256 of its spec.md bytes at that commit."
    anchor: "3-1-the-verb"
  - id: "R-2"
    kind: requirement
    text: "The specs are answered only when the tracked tree is clean and the head did not move while they were read; otherwise the member is absent with its reason, and no spec is named."
    anchor: "3-2-one-commit-or-none"
  - id: "I-1"
    kind: invariant
    text: "The verb appends no record, writes no file, fetches nothing and contacts no host."
    anchor: "3-1-the-verb"
  - id: "R-3"
    kind: requirement
    text: "Spec 129's publisher reads ratify items, the ready set and the lifecycle lines from this verb, under its section 3.3 rule 3, and from no other."
    anchor: "3-3-how-spec-129-reads-it"
  - id: "V-1"
    kind: verification
    text: "Each row of section 3.4's table gives the answer that row names, and the repository and the product home hold the same bytes before and after."
    anchor: "3-4-scenarios"
    inputs:
      - "specs/129-inbox-publisher/spec.md"
---

# 192: The corpus at a checkout's head

## 1. Purpose

Spec 129 section 3.3 raises a `ratify` item for each draft and sends two
snapshots of a repository: its ready set, and each spec's lifecycle. It reads
them at a commit, and only from a clean checkout at the head of its default
branch. Its section 3.10 names two surfaces that do not exist for this and
leaves them to a later spec:

- a `--json` answer naming a checkout's head commit, its default branch's
  remote-tracking head and whether its tracked tree is clean;
- the drafts `work list` does not list, since it lists ready specs only.

`work list` also gives no digest of a `spec.md`, which is a `ratify` item's
subject, and no `implementation`. This spec is those reads.

## 2. Territory

One verb in `crates/statecraft-cli/`, and the publisher's reads of it in
`crates/statecraft-host/`. This spec claims no unit of its own; the
implementing change declares an `extends` edge on each crate.

## 3. Behavior

### 3.1 The verb

```
statecraft-cli project specs <path> [--json]
```

`path` is resolved against the registry as `work list` resolves it. The
answer, exit 0:

| Member | Value |
|---|---|
| `head` | the commit `HEAD` names |
| `defaultHead` | the commit of the remote-tracking ref of `origin`'s default branch, as the local repository holds it, or `null` when it holds none |
| `clean` | whether no tracked file differs from `HEAD`, in the index or the working tree; untracked files do not count |
| `specs` | the list below, or `{ "absent": reason }` (section 3.2) |

Each entry of `specs`, in id order:

| Member | Value |
|---|---|
| `id`, `status`, `implementation` | as spec-spine's `registry list --json` answers them |
| `ready` | whether `registry plan --json` lists it as ready |
| `digest` | `sha256:` and the SHA-256 of the bytes of its `spec.md` at `head` |

1. The verb runs spec-spine as `work list` does (spec 003 section 3.1), with
   the same refusals. It reads no compiled artifact itself.
2. `ready` is spec-spine's answer, before this product's lifecycle policy
   (spec 003 section 3.1.1). A ready draft is not work to run.
3. It fetches nothing: `defaultHead` is as old as the last fetch.

### 3.2 One commit or none

spec-spine reads the working tree, and the digest is of a commit. They are the
same corpus only when the tree is clean. So:

| Reason | When |
|---|---|
| `tree-not-clean` | `clean` is `false` |
| `head-moved` | `HEAD` or the tree changed between the first read and the last |
| `spec-not-at-head` | a spec spine lists has no file at `head`, as an untracked one |

Under each, `specs` names no spec. A partial list would read as specs that
were removed.

### 3.3 How spec 129 reads it

1. A checkout may publish `ratify` items and snapshots when `defaultHead`
   equals `head` and `specs` is a list. Otherwise it publishes neither, and
   `host status` says `checkout-not-at-head`, as spec 129 section 3.8 has it.
2. A `ratify` need is each entry with `status` `draft`; its subject is the
   entry's `digest`, its commit `head`. This replaces "a row of `work list
   --json`" in that section's table, and its rule 7.
3. The item is resolved when the entry's `status` is no longer `draft`, and
   withdrawn when no entry has the id, each citing `head`.
4. The ready set is the ids with `ready` `true`. The lifecycle lines are the
   entries whose `status` became `approved` since the last list published,
   one line each, as platform spec 011's route takes them; a first list gives none.

### 3.4 Scenarios

| Given | Answer |
|---|---|
| A clean checkout at its default branch's head | `defaultHead` equals `head`; every spec, a draft that is not ready included, with its file's digest |
| A clean checkout on another branch | `head` and `defaultHead` differ; `specs` is the list at `head` |
| A changed tracked file | `clean` `false`; `specs` absent, `tree-not-clean` |
| An untracked file outside the corpus | the first row's answer |
| An untracked `spec.md` that spec-spine lists | `specs` absent, `spec-not-at-head` |
| No remote | `defaultHead` `null` |
| An unregistered path | refused, exit 2 |

## 4. Out of scope

- Fetching, and any judgement of how old `defaultHead` is.
- Ratifying, and what a person sees of a draft.
- A reason for a spec that is not ready, which `registry plan` gives.
- `host-update` items, which spec 121 section 3.8's updater gives.

## 5. Resolved decisions

**2026-12-23: one verb for both reads.** The commit and the specs are true
only of each other. Two verbs would let the checkout move between them, and
the publisher would have to detect it.

**2026-12-23: a list or nothing.** Spec 129 withdraws an item whose spec is
absent. An answer that left out what it could not read would withdraw a draft
that still waits.

**2026-12-24 (owner's decision, "both as recommended").** Every draft at the
default branch's head raises an item, ready or not (item 1), and the verb is
`project specs` (item 2). Cost: a person sees drafts that cannot be built yet.

**2026-12-25 (implementation): what `project specs` answers.** Where the text
was silent:

- *`defaultHead`* is what `refs/remotes/origin/HEAD` names. A clone made
  without it falls back to `landing.default_branch` as committed at `head`,
  and with neither it is `null`.
- *A dirty tree* is reported before spec-spine is run, so a corpus that does not
  compile because of an uncommitted edit still answers `tree-not-clean`.
- *Two reasons at once:* the first row of section 3.2's table that holds is the
  one answered. A tree that changed during the read is no longer clean, so it is
  `tree-not-clean`, and `head-moved` says that the commit is another.
- *A command that failed* is a refusal even when it printed a list.
  `work list` is unchanged.
- *Every file is read by one git process.* Spec 129's publisher asks each
  cycle, so the number of processes must not grow with the corpus.

**2026-12-25 (implementation): two checkouts of one repository.** The last to
publish holds the open `ratify` items, and only it resolves or withdraws them.

**2026-12-25 (implementation): a lifecycle line sent again** names the commit it
was first read at.

**2026-12-25 (owner's decision, "open decisions: recommendations"): a repository
no checkout names any more.** Its open `ratify` items stay open until a person
acts: no corpus is left to say what became of them. Not chosen: closing them
when a checkout's declaration changes, since the drafts may still wait.

## 6. Open for the owner

Nothing is open. Both items are answered in section 5 and kept as written.

1. **Which drafts raise an item.** (a) Every draft at the default branch's
   head. (b) Only a draft spec-spine calls ready, as spec 129's table has it
   through `work list`.
   Recommendation: (a). A draft that depends on an unfinished spec can still
   be read and ratified, and its item would otherwise come and go as other
   specs finish.
   Consequence: with (b), section 3.3 rule 2 adds `ready` `true`, and a draft
   that stops being ready needs a closing rule that spec 129 does not have.

2. **Where the verb sits.** (a) `project specs`. (b) Members of `work list`.
   Recommendation: (a). `work list` answers what to run next under this
   product's policy; this is the whole corpus at a commit.
   Consequence: with (b), `work list` gains rows no reader of it expects.

## Verification

```verify:cli
cargo test -p statecraft-cli --locked --test project_specs
cargo test -p statecraft-host --locked --test publish corpus
cargo test -p statecraft-hosted --locked --test items
cargo test -p statecraft-hosted --locked --test moves
```
