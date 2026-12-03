---
id: "081-base-ignored-paths-outside-the-candidate"
title: "A path the base ignores is outside the candidate: it is not read, not bounded and not judged, and the answer counts it"
status: approved
implementation: complete
created: "2026-12-03"
summary: >
  Amends spec 005 section 3.19 rule 2 and spec 004 section 3.18 rule 4. To
  judge cleanliness, `accept` reads every file in the attempt's workspace
  under a byte bound, and only afterwards asks which of the extra paths the
  base ignores. A session that ran `cargo test` leaves gigabytes of build
  output there, so on 2026-12-02 the first live `accept` ended with no
  acceptance and the detail "workspace exceeds byte bound". This spec
  decides what is in the candidate before anything is read: a path the
  candidate's commit tracks, and an untracked path the base's committed
  ignore rules do not ignore. Everything else is excluded: never opened,
  outside every bound, and counted in the answer so that the exclusion is
  evidence. A candidate cannot widen the exclusion, because no rule is read
  from it.
amends:
  - "005-acceptance-and-evidence"
  - "004-execution-adapter"
extends:
  # The workspace read: which entries are opened, which are measured only,
  # and what the bounds count.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: corrective }
  # The trusted git invocation that answers an ignore question from the base
  # export alone.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # Candidate identification in `accept`, the answer's exclusion member, and
  # the acceptance through the binary.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
depends_on:
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The candidate's work tree is the paths the candidate's commit tracks and the untracked paths the base's rules do not ignore; a tracked path is read whatever rule matches it, and tracked is read from the commit's tree, never from the workspace's index."
    anchor: "3-1-what-is-in-the-candidate"
  - id: "R-2"
    kind: requirement
    text: "The rules are the .gitignore files in the tree of the attempt's recorded base commit and nothing else: no ignore file of the workspace or of the candidate's commit, no info/exclude, and no user or system exclude file."
    anchor: "3-2-the-rules-and-where-they-are-read"
  - id: "I-1"
    kind: invariant
    text: "No byte the candidate wrote can move a path out of the candidate: a path ignored only by a rule the base does not carry is read, and when untracked it is named dirty."
    anchor: "3-2-the-rules-and-where-they-are-read"
  - id: "R-3"
    kind: requirement
    text: "An excluded path is never opened, an excluded directory is never read beyond measuring it, and neither counts toward the per-file bound, the total byte bound, the entry bound or the refusal of a nonregular entry."
    anchor: "3-3-what-exclusion-means"
  - id: "R-4"
    kind: requirement
    text: "A symbolic link is never followed and is never a directory to a rule; an untracked link the base does not ignore is read as its link text and is dirty."
    anchor: "3-4-symbolic-links"
  - id: "R-5"
    kind: requirement
    text: "Whenever the workspace was read to its end, accept's answer states the number of excluded entries, their total bytes, and whether the measurement is complete; the receipt is unchanged."
    anchor: "3-5-what-the-answer-says"
  - id: "R-6"
    kind: requirement
    text: "A refusal on a bound names the bound, and the bounds on what is read are unchanged."
    anchor: "3-6-the-bounds"
  - id: "V-1"
    kind: verification
    text: "A workspace whose base-ignored directory holds more than the total byte bound is accepted and the answer counts it; a path ignored only by a rule the candidate added is dirty; a tracked file under an ignored directory is read; info/exclude and a user exclude file ignore nothing; an ignored link is counted and not followed; an oversized path the base does not ignore still refuses, naming the bound."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter/src/boundary/native.rs"
      - "crates/statecraft-cli/src/accept.rs"
---

# 081: A path the base ignores is outside the candidate

## 1. Purpose

Spec 005 section 3.19 rule 2 judges whether the candidate's work tree was
clean by reading the workspace as data and comparing it with the candidate's
commit, "using ignore rules read from the trusted base and never from the
workspace". The implementation reads first and asks afterwards: every file in
the workspace is opened and held, under 64 MiB a file and 1 GiB in all, and
only then is each path the commit does not carry put to the base's rules.

A session that builds leaves its build output in the workspace. The first
live `accept`, on 2026-12-02, met 4.9 GB under `target/` and ended `no
acceptance`, `candidate-unidentified`, "workspace exceeds byte bound". Every
attempt at a project that compiles ends the same way, so nothing the local
loop produces can be accepted.

The rule already says what the base ignores is not part of the candidate.
This spec makes that the first question rather than the last: what the base
ignores is never read, so it cannot exceed a bound, and what is left out is
counted where the operator can see it.

## 2. Territory

- `crates/statecraft-adapter/` (spec 004's, extended): the workspace read,
  which takes the decision of what to open from its caller and measures what
  it does not open.
- `crates/statecraft-run/` (spec 003's, extended): the trusted git
  invocation that answers ignore questions from an export of the base.
- `crates/statecraft-cli/` (spec 006's, extended): candidate identification
  in `accept`, the answer's exclusion member, and the acceptance tests.

## 3. Behavior

### 3.1 What is in the candidate

The candidate stays what spec 005 section 3.1 says: a commit, with the
assertion that the work tree was clean. This section fixes which paths of
the workspace that assertion is about.

A path is **tracked** when the tree of the candidate's commit holds it. The
commit is the one read from the attempt's branch after the verified import
(spec 004 section 3.18 rule 4). The workspace's index is the child's to
rewrite and is never consulted.

Each entry of the workspace is exactly one of:

| Entry | In the candidate | What `accept` does |
|---|---|---|
| A tracked path | Yes | Reads it and compares it with the commit. A difference is dirty. |
| A directory that holds a tracked path | Yes | Enters it. |
| An untracked path the rules do not ignore | Yes | Reads it and names it dirty. |
| An untracked path the rules ignore | No: **excluded** | Section 3.3. |
| The workspace's own `.git` entry | No | Skipped, as before, and not counted as excluded. |

**Tracked wins.** A tracked path is read whatever rule matches it, and a
directory is entered when any tracked path lies beneath it, whatever rule
matches the directory. Inside such a directory the untracked entries are
still put to the rules, so a file force-added under `target/` is compared
and its untracked neighbors are excluded. This is what git does with a
tracked file that matches an ignore rule.

A directory the rules ignore that holds no tracked path is excluded whole.
Nothing beneath it is put to the rules, so a later rule cannot re-include a
path under it; git behaves the same way.

### 3.2 The rules, and where they are read

The rules are the `.gitignore` files in the tree of the **attempt's recorded
base commit** (spec 003 section 3.2), at every depth, each governing its own
directory and below, with git's precedence and negation. They are evaluated
by the trusted git of spec 004 section 3.18 rule 4 against an export of that
commit. A path is put to them by its name relative to the workspace root and
its kind as the held directory reports it, directory or not.

Nothing else is a rule:

1. **No ignore file of the workspace or of the candidate's commit.** An
   ignore file the candidate added, edited or deleted is an ordinary path:
   tracked, it is compared; untracked, it is dirty. The base's copy of that
   file keeps governing, including when the candidate deleted it.
2. **No `info/exclude`**, of the target's Git directory or of the
   workspace's administrative directory.
3. **No user or system exclude file**, whatever `core.excludesFile` names.

Rules 2 and 3 exclude files the candidate did not write. They are left out
because they are not at the base: two operators, or one operator and CI,
would otherwise identify different candidates from the same commit and the
same workspace. The cost is stated: a path only the operator's own excludes
cover is dirty in a workspace, and the answer is to commit the rule.

A candidate therefore cannot hide a path. A path ignored only by a rule the
base does not carry is read; untracked, it is named dirty and no receipt is
minted (spec 005 section 3.4). When the ignore question cannot be answered,
there is no acceptance, with reason `candidate-unidentified`; no path is
excluded on a guess.

### 3.3 What exclusion means

An excluded file is never opened. An excluded directory is read only to
measure it (section 3.5). An excluded entry of any kind, a socket or a pipe
included, refuses nothing, because spec 004 section 3.18 rule 4 refuses what
is read and this is not. It counts toward no bound of section 3.6.

Excluded paths are not in the commit, so they are not in what the attempt
hands on: this product reads an attempt's result only through its branch.

**They are still in the workspace when the suite runs.** The suite runs in
the prepared workspace (spec 005 sections 3.2 and 3.19), and this spec
removes nothing from it. A suite can therefore read an excluded path, such
as a build cache, and a receipt does not say the result would be the same
without it. That is the position before this spec, which 3.19 rule 2 fixed
when it kept the suite's own files out of the candidate. A suite that needs
an ignored path nothing in the commit produces will pass here and fail on a
fresh checkout; the figures of section 3.5 are what tells a reader that
excluded content was present.

### 3.4 Symbolic links

No link is followed, in the candidate or outside it.

- A tracked link is read as its link text and compared with the commit.
- An untracked link the rules do not ignore is read as its link text and is
  dirty.
- An untracked link the rules ignore is excluded and counted as one entry of
  zero bytes. What it points to is not measured.
- A link is never a directory to a rule. A rule that names only directories
  (`target/`) does not match a link named `target`, wherever the link
  points, so such a link is in the candidate.
- An ignore file that is a link at the base contributes no rules.

### 3.5 What the answer says

Whenever the workspace was read to its end, `accept`'s answer carries
`candidateExclusions`:

| Member | Meaning |
|---|---|
| `entries` | Excluded entries that are not directories. |
| `bytes` | The sum of the sizes of the excluded regular files, as the file system reports them without opening the files. |
| `complete` | `false` when the measurement stopped early, in which case the two figures are lower bounds. |

The measurement stops, and never refuses, at 1,000,000 excluded entries or
at a directory more than 128 levels below the workspace root. The text
output states the same three facts on one line. The member is present with
zeros when nothing was excluded, and absent when the workspace was not read
to its end: an attempt that is not eligible, a boundary that could not be
established, and a candidate that could not be identified.

The receipt (spec 005 sections 3.4 and 3.14) is unchanged. It names the
commit, and no excluded path is in the commit.

### 3.6 The bounds

The bounds on what is read are the implementation's present ones and are
stated here for the first time: 64 MiB for one file, 1 GiB for all files
read, 100,000 entries, 128 levels, and 4,096 bytes of link text. Spec 004
section 3.18 rule 4's "bounded in size" is these, counted over the entries
of the candidate (section 3.1) and nothing else.

A path over a bound that the base does not ignore still ends in no
acceptance with reason `candidate-unidentified`. The detail names which
bound was exceeded.

## 4. Out of scope

- **Removing excluded paths before the suite, or running the suite on a
  fresh export of the commit.** Either would make a receipt independent of
  excluded content. Either also makes every suite build from nothing inside
  its deadline. Section 3.3 states the present position instead of changing
  it.
- Naming the excluded paths. The answer counts them.
- Raising or configuring a bound.
- The export of a commit (spec 004 section 3.18 rule 4), which holds tracked
  paths only and is read whole.
- Ignore rules anywhere else in this product: spec 002's managed
  `.gitignore` fragment and spec 009's are unchanged.

## 5. Resolved decisions

**2026-12-03: the rules are the base's, and only the committed ones.** The
owner's decision. The base is what the candidate is judged against and what
the authority set is read from (spec 005 section 3.3); a candidate that
could add an ignore rule could remove its own leftovers from the cleanliness
judgment. Committed rules alone keep the identification a function of the
base, the commit and the workspace.

**2026-12-03: tracked wins.** A rule that matches a tracked path says
nothing about it in git, and here the tracked path is the candidate's own
content. Excluding it would let a base rule hide a change the commit makes.

**2026-12-03: excluded paths are counted, not listed.** A build directory
holds tens of thousands of entries. Two numbers and a completeness flag show
that exclusion happened and how much; the rules themselves are in the base
for anyone who needs the names.

**2026-12-03: the measurement never refuses.** A refusal on the size of what
is excluded would be the defect this spec removes, moved to a larger number.
Past its own limit the measurement says it is incomplete.

**2026-12-03: the receipt does not carry the figures.** The receipt's shape
is the compatibility surface of spec 005 section 3.14, shared with another
product. The figures describe the workspace at one moment, not the commit
the receipt binds.

**2026-12-03: the points the draft left to the owner.** Ignored paths stay
in place while the suite runs, and whether the suite should run without them
is a separate decision. The target's `info/exclude` is not a rule. Exclusion
is evidenced by count, bytes and completeness in `accept`'s answer and not in
the receipt.

**2026-12-03: implementation complete, and the choices the text left
open.** One `git check-ignore` process answers every question of an
identification, against the base export and a Git directory written empty
for it, so no `info/exclude`, index or local configuration is read. With no
configuration a rule is matched by exact case on every platform, whatever
the target's `core.ignoreCase`. A path the base export holds as the other
kind, a directory where the workspace has a file or the reverse, is not put
to the rules and stays in the candidate, because git would read its kind
from the export. A question git refuses, such as a path beyond a link of the
base, ends in `candidate-unidentified`. A directory is put to the rules as a
directory only when it is one; a tracked path and a directory holding one
are never asked about. The measurement counts an entry it cannot stat or a
directory it cannot open as incomplete rather than as a refusal.
`candidateExclusions` is absent from every answer that carries a boundary
diagnostic, including a suite that could not be launched after the candidate
was identified. A refusal on the file, total, depth or link bound also names
the path. The tests are `candidate_read` (the read), `base_ignore` (the
rules) and `contract_binding`'s `candidate_identity_` tests (through the
binary); the first of those is the 2026-12-02 case, a base-ignored
directory of 2 GiB beside the 1 GiB bound.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-adapter --locked --test candidate_read
cargo test -p statecraft-run --locked --test base_ignore
cargo test -p statecraft-cli --locked --test contract_binding candidate_identity_
```
