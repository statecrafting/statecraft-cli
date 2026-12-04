---
id: "084-the-run-commits-the-candidate"
title: "The run commits the candidate: when an attempt completes, the supervisor builds one deterministic commit from the workspace, and acceptance reads that commit"
status: approved
implementation: complete
created: "2026-12-03"
summary: >
  Amends specs 003, 004, 005 and 081. Acceptance judges a commit, and nothing
  makes one: the session is not asked to commit, the supervisor does not, and
  on 2026-12-02 the first live managed run ended `completed` with seven
  modified files and one new directory uncommitted, so `accept` could only
  answer that the work tree was dirty. This spec has the supervisor build the
  candidate when an attempt ends `completed`: one commit whose tree is the
  workspace read as data (every path the base tracks, and every other path
  the base's committed ignore rules do not ignore), whose parent is the
  attempt's base, and whose author, dates and message are fixed, so its
  identity is a function of the base, the bytes, the run and the attempt. It
  is named by a reference no session can write. `accept` reads that commit
  and no object a session wrote. A completed attempt that changed nothing has
  an empty candidate, which is a named state and not a commit.
amends:
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "081-base-ignored-paths-outside-the-candidate"
extends:
  # The candidate build: the tree written from the workspace read as data,
  # the commit, the candidate reference, and the `candidate` member of the
  # attempt's outcome.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The workspace read reports what a tree entry needs: the kind of each
  # entry and whether a regular file is executable.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # The `no-candidate` reason beside the other reasons acceptance was not
  # attempted.
  - { spec: "005-acceptance-and-evidence", unit: { kind: directory, path: "crates/statecraft-acceptance/" }, nature: additive }
  # The build at an attempt's conclusion and `run show`; and, changing what
  # exists, candidate identification in `accept` and the prompt.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
depends_on:
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "005-acceptance-and-evidence"
  - "006-command-surface"
  - "081-base-ignored-paths-outside-the-candidate"
  - "082-judges-and-decision"
obligations:
  - id: "R-1"
    kind: requirement
    text: "When a run attempt's outcome is completed, the supervisor builds the candidate after every supervised process of the attempt has ended and before the outcome is appended; no other outcome builds one, and the session is neither asked nor needed to commit."
    anchor: "3-1-when-the-candidate-is-built"
  - id: "R-2"
    kind: requirement
    text: "The candidate's tree holds every path of the workspace that the attempt's base commit tracks and every other path the base's committed ignore rules do not ignore, each read as data with its bytes unchanged; the workspace's index, its ignore files, its attributes and its Git files decide nothing."
    anchor: "3-2-what-the-tree-holds"
  - id: "R-3"
    kind: requirement
    text: "The candidate is one unsigned commit whose only parent is the attempt's base commit, whose author, committer, dates and message are fixed by this product from the base, the run and the attempt, and which is made with no hook and no user, system or repository configuration."
    anchor: "3-3-the-commit"
  - id: "I-1"
    kind: invariant
    text: "The candidate commit's identity is a function of the base commit, the workspace's bytes, the run and the attempt number: two builds of the same four give the same commit."
    anchor: "3-3-the-commit"
  - id: "R-4"
    kind: requirement
    text: "The candidate is named by a reference outside every writable root of every confinement, created once per attempt and never moved; the attempt's private branch is not moved by the build."
    anchor: "3-4-the-candidate-reference"
  - id: "R-5"
    kind: requirement
    text: "A build ends in exactly one of committed, empty, unreadable, base-differs or not-built; a workspace whose tree equals the base's is empty and gets no commit and no reference; none of the five changes the attempt's outcome."
    anchor: "3-5-the-candidate-state"
  - id: "R-6"
    kind: requirement
    text: "The attempt's outcome record names the candidate's state and, when committed, its commit, tree, parent and reference, with the counts of what was read and what was excluded."
    anchor: "3-6-what-the-record-says"
  - id: "R-7"
    kind: requirement
    text: "For an attempt whose record names a candidate, accept judges the recorded commit, checked against the candidate reference, and reads no object from the attempt's own object directory; a state other than committed is not-attempted with reason no-candidate."
    anchor: "3-7-what-accept-reads"
  - id: "I-2"
    kind: invariant
    text: "A commit a session makes is never the candidate and never part of it: nothing of this product reads it to build, judge or deliver."
    anchor: "3-8-commits-a-session-makes-and-the-prompt"
  - id: "V-1"
    kind: verification
    text: "A completed attempt that left modified, deleted, new and base-ignored paths uncommitted gets one commit holding the first three and not the fourth, and accept accepts it; building twice gives the same commit; a session's own commit, a hook and a signing configuration change nothing; an unchanged workspace is empty and accept answers no-candidate; a socket in the workspace is unreadable; the candidate reference cannot be written from inside the confinement; a workspace changed after the build is dirty."
    anchor: "verification"
    inputs:
      - "crates/statecraft-run/src/session.rs"
      - "crates/statecraft-run/src/trusted_git.rs"
      - "crates/statecraft-cli/src/accept.rs"
---

# 084: The run commits the candidate

## 1. Purpose

Spec 005 section 3.1 judges "a commit sha in the prepared workspace". Spec
004 section 3.18 rule 3 gives the session an object directory, a branch and
a worktree administrative directory "for its own commits". Between the two
nothing says who commits, and nothing does:

- The prompt of a `run` attempt is one sentence, "Implement `<spec>` in this
  workspace." It does not mention a commit.
- The supervisor makes none. At conclusion it imports the session's objects
  (spec 004 section 3.18 rule 4) and records the outcome.
- The tests that exercise `accept` commit in the fixture's workspace
  themselves, so no test has a provider that leaves work uncommitted.

The first live managed run, on 2026-12-02, ended `completed` with zero
refusals and a real implementation: seven modified files and one new
directory in the workspace, an empty object directory, and a private branch
still on the base. `accept` reads the branch, so it could only answer
`work-tree-dirty`. Every attempt of a session that is not told to commit
ends the same way.

Telling the session to commit would close the gap and leave the candidate's
identity to the session: its author, its dates, whichever hook and signing
configuration it meets, how many commits it makes and what it leaves out of
them. This spec has the supervisor make the commit instead, from bytes it
reads itself, so the candidate is the same commit whoever builds it and the
session needs no ability to write Git at all.

## 2. Territory

- `crates/statecraft-run/` (spec 003's, extended): the candidate build and
  the `candidate` member of the outcome.
- `crates/statecraft-adapter/` (spec 004's, extended): the workspace read,
  which reports each entry's kind and a regular file's executable bit.
- `crates/statecraft-acceptance/` (spec 005's, extended): the reason
  `no-candidate`.
- `crates/statecraft-cli/` (spec 006's, extended): the build at conclusion,
  candidate identification in `accept`, the prompt, `run show`.

## 3. Behavior

### 3.1 When the candidate is built

The supervisor builds the candidate for an attempt of `run`, at its
conclusion, when the outcome it has decided (spec 003 section 3.4) is
`completed`. The build happens:

1. after the provider process and every supervised process of the attempt
   (spec 004 section 3.18 rule 1) has ended;
2. after the object import and the reference cleanup of spec 004 section
   3.18 rule 4, which are unchanged;
3. before the attempt's outcome record is appended, so the outcome carries
   the result (section 3.6).

An attempt whose outcome is `failed`, `refused`, `interrupted` or
`cancelled` builds nothing, and its outcome carries no `candidate` member:
spec 005 section 3.1.1 does not attempt acceptance for it. The managed-startup
trial and a judge session (spec 082) are not `run` attempts and build
nothing.

The session is not asked to commit and does not need to. Section 3.8 says
what becomes of a commit it makes anyway.

A supervisor that stops between the build and the outcome record leaves an
attempt with no outcome, which spec 003 section 3.6 reconciles as it does
today. Whatever the build wrote is then named by no record and read by
nothing.

### 3.2 What the tree holds

The tree is written by this product from the workspace read as data, in the
way spec 004 section 3.18 rule 4 fixes: relative to the directory handle
taken before launch, following no symbolic link, under the bounds of spec
081 section 3.6.

Each entry of the workspace is exactly one of:

| Entry | In the tree |
|---|---|
| A path the tree of the attempt's base commit holds | Yes, with the workspace's bytes. Absent from the workspace, it is absent from the tree: a deletion. |
| A directory that holds such a path | Entered. |
| Any other path the rules do not ignore | Yes. |
| Any other path the rules ignore | No: excluded, and measured as spec 081 section 3.5 measures. |
| The workspace's own `.git` entry | No. Skipped and not counted. |

The rules are those of spec 081 section 3.2 and no others: the `.gitignore`
files in the tree of the attempt's recorded base commit. A path the base
tracks is read whatever rule matches it.

An entry becomes a tree entry by its kind, as the held directory reports it:

| Kind | Tree entry |
|---|---|
| Regular file | A blob of its bytes, mode `100644`, or `100755` when its owner-execute bit is set. |
| Symbolic link | A blob of its link text, mode `120000`. The link is not followed. |
| Directory | A tree, when it holds at least one entry of the tree. An empty directory adds nothing. |
| A base entry that is another repository's commit (mode `160000`) | Carried over from the base's tree unchanged. Its directory is not entered. |
| Anything else: a socket, a pipe, a device; or an entry named `.git` below the workspace root | None. The build ends `unreadable` (section 3.5), naming the path. |

Bytes are written as they are read. No attribute, filter, line-ending or
encoding conversion is applied, in either direction. This is the comparison
`accept` already makes between a workspace file and a commit's blob (spec
005 section 3.19 rule 2), and it has the same limit: a repository whose
attributes convert content between the object store and the work tree would
show unconverted files as changed. No such repository is supported by either
reading.

Nothing the session can write decides what is in the tree except as content.
The workspace's index, the ignore files in the workspace, `info/exclude`,
any attribute file and the workspace's Git files are not consulted. A path
the base ignores and does not track cannot enter a candidate; a path the
base does not ignore cannot be kept out of one except by removing it.

### 3.3 The commit

The candidate is one commit:

| Member | Value |
|---|---|
| Tree | The tree of section 3.2. |
| Parent | Exactly one: the attempt's recorded base commit (spec 003 section 3.2). |
| Author and committer | `statecraft <candidate@statecraft.invalid>`, both. |
| Author and committer dates | The committer date of the base commit, in UTC, both. |
| Message | `statecraft candidate <run-id> attempt <n>` and a line break. |
| Signature | None, and no other header. |

It is made with the trusted Git of spec 004 section 3.18 rule 4, in the
target's common Git directory named explicitly, with the identity and the
dates supplied by this product. No hook runs. No system, user or repository
configuration supplies a value, so a `commit.gpgsign`, a signing key, a
template or an identity configured anywhere changes nothing. The objects are
written to the target's shared object store by this product, which computes
each object's identity from the bytes it read; no object is taken from the
attempt's own object directory.

So the commit's identity is a function of four things: the base commit, the
workspace's bytes as section 3.2 selects them, the run and the attempt
number. Building again from the same four gives the same commit.

The commit is unsigned because it is never published. `land open` (spec 082
section 3.9) delivers a commit of its own, built from the accepted tree,
with the operator's identity, and signs that one when the project requires
signed commits.

### 3.4 The candidate reference

A `committed` candidate is named by

```
refs/statecraft/candidates/<run-id>/<attempt>
```

in the target's common Git directory. The supervisor creates it once, only
if it does not exist, and nothing in this product moves or deletes it. A
reference of that name that already holds the same commit is left as it is
(a build repeated after an interruption); one that holds another commit ends
the build `not-built`.

The reference lies outside every writable root of spec 004 section 3.18 rule
3 and of spec 005 section 3.19 rule 1, so a session, a later attempt's
session and a verification suite can read it and cannot write it. Each
attempt has its own, so an earlier attempt's candidate stays what its record
says after a later attempt builds another.

**The private branch is not moved.** `refs/heads/statecraft/<run>/work`
stays where the session left it. The workspace's `HEAD` and index therefore
still describe the base, and a session that reads `git status` in a rework
attempt (spec 082 section 3.8) sees the run's whole change against the base
as uncommitted work, which is what it is.

### 3.5 The candidate state

A build ends in exactly one state:

| State | When | Commit and reference |
|---|---|---|
| `committed` | The tree differs from the base commit's tree, and the commit and the reference were written. | Both. |
| `empty` | The tree equals the base commit's tree. | Neither. An empty commit is never made. |
| `unreadable` | The workspace could not be read as section 3.2 requires: a bound of spec 081 section 3.6 was exceeded, an entry has a kind no tree holds, or the ignore question could not be answered. The detail names the path and the bound or the kind. | Neither. |
| `base-differs` | The attempt's base commit is not the base commit recorded by the attempt the workspace was prepared for. Its files descend from another commit, and a tree of them on this parent would undo whatever lies between the two. | Neither. |
| `not-built` | Anything else: the supervisor could not establish that every supervised process had ended, a Git step failed, or the reference holds another commit. The detail says which. | Neither is relied on. |

The state says nothing about the attempt. Its outcome stays `completed`
under spec 003 section 3.4, whose five outcomes are unchanged: the attempt
reached its own end, and what it left is described separately.

### 3.6 What the record says

The attempt's outcome detail gains a member, `candidate`:

| Member | Meaning |
|---|---|
| `state` | One word of section 3.5. |
| `commit`, `tree` | The identities, when `committed`. |
| `parent` | The base commit the candidate was built on. |
| `reference` | The reference of section 3.4, when `committed`. |
| `entries`, `bytes` | Blobs written into the tree, and their total size. |
| `exclusions` | `entries`, `bytes` and `complete`, as spec 081 section 3.5 defines them. |
| `detail` | For `unreadable`, `base-differs` and `not-built`: what was met, in one line. |

`run show` renders the member. An attempt concluded before this spec has
none and reads `not-recorded`, never `empty`.

### 3.7 What accept reads

For an attempt whose outcome carries a `candidate` member:

1. **`committed`.** The candidate is the recorded commit. `accept` reads the
   candidate reference with the trusted Git and requires it to hold that
   commit; otherwise there is no acceptance, reason `candidate-unidentified`.
   Spec 081's "tracked" is that commit's tree. The assertion that the work
   tree was clean compares the workspace with it exactly as spec 081 fixes,
   so a workspace changed after the build is dirty and its paths are named.
   The assertion that HEAD did not move reads the candidate reference before
   and after the suite. `accept` imports and reads no object from the
   attempt's own object directory.
2. **Any other state.** Acceptance is not attempted: `not-attempted`, reason
   `no-candidate`, naming the state and its detail. No suite runs and no
   receipt is written. `accept` exits as it does for the other reasons of
   spec 005 section 3.1.1.

For an attempt with no `candidate` member, `accept` identifies the candidate
from the private branch as before this spec.

The suite still runs in the prepared workspace (spec 005 sections 3.2 and
3.19). Nothing here changes what it may write or what spec 081 section 3.3
says about excluded paths.

### 3.8 Commits a session makes, and the prompt

A session may still use Git in its workspace: the writable roots of spec 004
section 3.18 rule 3 are unchanged. A commit it makes moves its private
branch and nothing else. It is not the candidate, it is not a parent of the
candidate, and what it tracks does not decide what the tree holds: the tree
is the workspace's files, read at conclusion, whatever the session committed
or staged. The object import of rule 4 still runs and is still recorded; no
verb reads the imported commits to build, judge or deliver anything.

Two consequences are stated because a session cannot see them:

- **What the session leaves in the work tree is the candidate.** A scratch
  file, a log or a note that the base does not ignore is in the tree, where
  before this spec it made the work tree dirty and blocked acceptance.
  Change that a session stashed, or committed and then removed from the work
  tree, is not in it.
- **A new path the base ignores cannot be delivered.** Force-adding it does
  nothing. The base's rule has to change first, in a change of its own.

The prompt of a `run` attempt therefore gains one fixed paragraph after its
first sentence, shipped in the binary:

```
Leave your work in the work tree. When you finish, the run records every
file there that the repository does not ignore as the change: do not commit,
and remove any scratch file you do not want in it.
```

The prompt is advice to the session and is evidence of nothing. What bounds
the candidate is sections 3.2 to 3.4.

### 3.9 The amended specs

- **Spec 003 section 3.3**: the outcome record of a `completed` attempt
  carries `candidate` (section 3.6). **Section 3.4** is unchanged: no outcome
  is added.
- **Spec 004 section 3.18 rule 3**: the session's object directory, branch
  and worktree administrative directory remain writable roots, and the
  reason given for them, "its own commits", no longer describes the
  candidate. **Rule 4**: the supervisor writes the candidate's objects itself
  from the workspace read as data, into the shared object store, and names
  the commit by a reference outside every writable root; the import stands
  and nothing it brings in is the candidate.
- **Spec 005 section 3.1**: the candidate of an attempt that records one is
  the commit the supervisor built. **Section 3.1.1**: a `completed` attempt
  whose candidate state is not `committed` is `not-attempted` with reason
  `no-candidate`. **Section 3.19 rule 2**: for such an attempt the commit is
  read from the candidate reference, before and after the suite, and not
  from the attempt's branch.
- **Spec 081 section 3.1**: for an attempt that records a candidate, the
  commit whose tree defines "tracked" is the recorded commit, read from the
  candidate reference and not from the attempt's branch after an import.
  Because that tree was built from the base's tracked paths and the paths
  the base does not ignore, "a file force-added under `target/`" exists in a
  candidate only when the base already tracks it.

No acceptance command of the amended specs is replaced, so this spec
declares no `amends_verification`.

### 3.10 Observable negative cases

| Case | Required behavior |
|---|---|
| A session edits three files, deletes one, adds one and commits nothing | `committed`: one commit on the base holding all five changes. `accept` finds the work tree clean. |
| A session commits its work itself, with its own author and message | The same candidate commit as if it had not. Its commit is on the private branch and is read by nothing. |
| A session commits half its work and leaves the rest uncommitted | One candidate commit holding all of it. |
| The target's Git configuration sets `commit.gpgsign`, a signing key and a `core.hooksPath` | No signature, no hook run, the same commit identity. |
| The same workspace is built twice for one attempt | The same commit; the reference is left as it is. |
| A session writes nothing | `empty`; no commit, no reference; `accept` answers `not-attempted`, `no-candidate`. |
| A session leaves 4 GiB under a directory the base ignores | Excluded and counted; the candidate is `committed`. |
| A session adds a rule to `.gitignore` that covers a file it wrote | The file is in the tree, and so is the edited `.gitignore`. |
| A session force-adds and commits a file under a directory the base ignores | The file is not in the tree. |
| A session leaves a socket in a directory the base does not ignore | `unreadable`, naming the path; `accept` answers `no-candidate`. |
| A confined process tries to create or move `refs/statecraft/candidates/<run>/<n>` | Refused by the confinement. |
| A file in the workspace changes after the build | `accept` names it dirty; no receipt. |
| The candidate reference holds a commit other than the recorded one | No acceptance, `candidate-unidentified`. |
| An attempt ends `failed` | No build and no `candidate` member; `accept` answers `attempt-failed` as before. |
| A rework attempt changes one more file | `committed`: one commit on the run's base holding the whole change, under the new attempt's reference; the earlier attempt's reference is unchanged. |

## 4. Out of scope

- **Narrowing the session's writable roots.** With the supervisor
  committing, the object directory, the branch directory and the worktree
  administrative directory are no longer needed for the candidate. Removing
  them would make every `git status` and `git diff` a session runs fail on
  an index it cannot refresh, and is a decision about the session's tools,
  not about the candidate.
- **Removing the object import of spec 004 section 3.18 rule 4.** It stays,
  recorded as before.
- **Pruning candidate references.** They are small and keep each attempt's
  candidate reachable. Removing them when a run's workspace is released is a
  later change.
- **Building a candidate for an attempt that did not complete.**
- **Attribute and filter conversion** (section 3.2).
- **Whether the session should be told more about the change it leaves.**
  The prompt gains the one paragraph of section 3.8 and nothing else.
- **Delivery.** Spec 082 section 3.9 builds its own commit from the accepted
  tree; nothing here changes it.

## 5. Resolved decisions

**2026-12-03: the supervisor commits, not the session.** A commit the
session makes takes its identity from the session and from whatever Git
configuration the session meets. The record would then name a commit nobody
else could rebuild, and the candidate would be whatever the session chose to
add. Built by the supervisor from bytes it reads, the candidate is a function
of the base and the workspace, which is what spec 081 already made the
judgment of cleanliness.

**2026-12-03: one commit on the base, whatever the session committed.**
Keeping a session's commits and adding one for the remainder gives three
shapes of candidate (none of its commits, some, all) and puts
session-chosen authors, dates and messages into its history. One commit
whose parent is the base has one shape, is the same in a rework attempt as
in a first attempt, and is what `land open` delivers anyway: one commit on
the base.

**2026-12-03: tracked is read from the base, not from a session's commit.**
Reading it from the session's last commit would let a force-add bring an
ignored path in, and would make the tree depend on objects the session
wrote. Read from the base, the build needs nothing of the session's but its
files. The cost is that a new path the base ignores cannot be delivered
until the rule changes.

**2026-12-03: a reference of its own, and the private branch stays.** The
private branch's directory is a writable root of the session, so a later
attempt could move a candidate recorded there, and moving it under the
workspace would leave the workspace's index describing a commit that is no
longer its `HEAD`. A reference outside every writable root, one per attempt,
cannot be moved by anything supervised and leaves the workspace's own Git
state alone.

**2026-12-03: the dates are the base's.** A commit needs dates, and the
time of the build would make two builds of the same bytes two commits. The
base commit's committer date is fixed by the parent the commit already
names.

**2026-12-03: an empty candidate is a state, not a commit and not an
outcome.** An empty commit would be accepted on a suite the base already
passes and delivered as a pull request that changes nothing. A sixth attempt
outcome would amend spec 003 section 3.4 for something that is not about how
the attempt ended.

**2026-12-03: implementation, and the choices the text left
open.** The objects are written by one `git fast-import` stream that carries
the bytes, the identity, the dates and the message; Git still reads the
target's own configuration, and no value of it reaches the commit. The
stream needs a reference to commit to, so it commits to
`refs/statecraft/building/<run-id>/<attempt>`, which the next build
overwrites and every build removes; the candidate reference is created
afterwards, only when the tree differs from the base's. The workspace handle
is opened at conclusion: the workspace's parent directory is not writable by
the session, so the directory opened is the one that was launched in. A
supervised process the supervisor reports as surviving is `not-built`. The
attempt the workspace was prepared for is the run's first attempt. A `.git`
entry below the root is found among the paths read, so an empty one adds
nothing and refuses nothing. The directory of a base submodule entry is left
out through the exclusion and is counted in `exclusions`. The read's
executable bit is now the owner's alone, which `accept`'s comparison shares.
`accept`'s answer carries the recorded `candidate`, and `run show` lists
`candidates` for every attempt that has an outcome; one with no member,
whatever its outcome, reads `not-recorded`. The reading of a workspace is
one function, `candidate::read`, called by the build with the base's paths
and by `accept` with the candidate commit's. The test providers now leave a
file, since an attempt that changes nothing is no longer judged. The tests
are `candidate_build` (the commit and its reference), `candidate_read`'s
`entry_kind_` tests (the read), `contract_binding`'s `candidate_commit_`
tests (through the binary) and `protected_boundary`'s `candidate_reference_`
test (the confinement).

**2026-12-03: the decision's staleness check reads the recorded candidate.**
Spec 082's `review decide`, `review land` and `review hold` refuse
`candidate-moved` when the candidate identity, recomputed now, is not the
one the acceptance record names. That recomputation and `accept` share one
preparation, and both now take the attempt's recorded candidate: a recorded
candidate is checked against its reference under
`refs/statecraft/candidates/`, and only an attempt that recorded none is
identified from its branch after an import. Acceptance and the later check
therefore cannot name different commits for one attempt.
`review show` reports an acceptance as stale by the same reference: the
recorded candidate's, and the branch only for an attempt that recorded none.
Its `branchHead` member keeps its name and holds what that reference names.
A workspace changed after the build no longer makes an acceptance stale,
because it is not the candidate; a deciding verb still refuses
`candidate-moved` while the workspace differs from the candidate. Spec 082's
tests of these verbs made the candidate by committing in the workspace after
the run; they now have the session make the change, and move the candidate
reference directly where a stale acceptance is what is tested.

**2026-12-03: the build refuses what the export refuses, and what stays
open.** Two parts of section 3 are not yet established, so this spec is not
fully implemented; the rest of this entry records the choices made and what
remains.

A build that committed an entry the export `accept` judges from refuses (a
symbolic link whose text leaves the tree, a name that is not UTF-8, a `.git`
component written in another case such as `.GIT`) would record `committed`
for a candidate `accept` could only answer `candidate-unidentified` for. The
build therefore puts every entry it read to the
export's own rule, `trusted_git::export_refusal`, which the export also
applies, and ends `unreadable` naming the path (section 3.5); a link that
stays inside the tree is committed as before. The `fast-import` stream is
buffered. The exclusion counts of the build and of `accept` are one type,
`candidate::Exclusions`, with the serialized members unchanged. The comment
on `run show`'s `candidates` says what the code does. The tests are
`trusted_git`'s `export_refuses_an_entry_by_its_name_and_its_link_text`,
the CLI's `the_build_refuses_what_the_export_refuses_and_names_the_path`,
and four more `candidate_commit_` tests in `contract_binding`; the one for a
name that is not UTF-8 skips where the filesystem will not create such a
name.

Open, each a later change:

1. **Section 3.1 rule 1 is not established for a normal exit.** The
   supervisor (`crates/statecraft-adapter/src/supervisor.rs`,
   `read_supervised`) writes `survivingProcesses: null` when the provider
   exits normally, without probing the process group, and the build reads
   that member as "none survived". So a process a completed session left
   running never withholds a build, and the workspace may still be written
   while it is read. What is needed is a probe of the attempt's process
   group after a normal exit, with its result in the same member, so the
   build ends `not-built` when anything survives or the probe cannot answer.
   The adapter crate is spec 004's, and the change belongs to it.
2. **Candidate references outlive the record that numbers them.** The
   references of section 3.4 live in the target's Git directory, and a
   run's attempt history lives in the product home. With a home that was
   reset and a repository that kept its references, attempt numbers start
   again at 1, each build finds `refs/statecraft/candidates/<run-id>/<n>`
   already holding another commit, and every build ends `not-built`. Section
   3.4 forbids moving a reference and section 4 leaves pruning out, so
   which gives way (the name, the rule, or the reference) is a decision
   this spec does not make.

**2026-12-04: item 1 is closed, and item 2 is spec 090's.** Item 1 holds since
spec 004's supervisor ends a completed child's group and reads only "no such
process" as gone: a descendant that holds a pipe is waited for under the
deadline, one that does not is killed, and one that answers after the kill, or
a probe that cannot answer, is reported and withholds the build. The tests are
`contract_binding`'s
`candidate_commit_a_process_the_session_left_running_is_ended_before_the_build`
and the CLI's
`a_reported_survivor_or_an_unanswered_probe_ends_the_build_not_built`. Item 2
is decided outside this spec: section 3.4's create-once rule stands as
written, and spec 090 gives a run's references the life of its workspace.
Until that is built, a reset home whose workspace stayed still finds the
references and its build ends `not-built` naming the reference, as section 3.5
says. Section 3 has no other part left to establish.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-run --locked --test candidate_build
cargo test -p statecraft-adapter --locked --test candidate_read entry_kind_
cargo test -p statecraft-cli --locked --test contract_binding candidate_commit_
cargo test -p statecraft-cli --locked --test protected_boundary candidate_reference_
```
