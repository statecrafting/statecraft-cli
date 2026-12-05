---
id: "101-provider-token-helper"
title: "The operator's provider token may come from a credential helper the operator configures in the product home, and never from one a repository names"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 002, 042 and 051. Spec 042's provider token is a file under
  the product home, written once by `provider token set`, and spec 051's
  gateway reads it from there. An operator who keeps the token in a password
  manager or a keychain must copy it into that file and keep the copy
  current. This spec adds a second backend: a helper command, recorded as an
  argument vector in an owner-only document beside the token file, which
  the supervisor runs with no shell and whose standard output is the token.
  The run has a timeout and an output bound, discards standard error, and
  may cache the token in memory only. A failure refuses the launch as an
  absent token does. Only the operator configures a helper, through the
  product home. A repository's committed declaration, a team policy and a
  run argument can never name one, because a checked-out repository must
  not choose a program the supervisor runs with the operator's authority.
  The token is never written to a file or a record; the record names only
  the backend class.
amends:
  - "002-environment-lifecycle"
  - "042-per-run-provider-configuration"
  - "051-host-held-provider-credentials"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-environment/" }, nature: additive }
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "004-execution-adapter"
  - "042-per-run-provider-configuration"
  - "046-secret-type"
  - "051-host-held-provider-credentials"
obligations:
  - id: "R-1"
    kind: requirement
    text: "A configured helper is run as its recorded argument vector with no shell, standard input empty, standard error discarded unread, in its own process group, and is killed with its descendants at its timeout; a non-zero exit, a timeout, output past 16 KiB, or output that is not one valid token refuses the launch with exit 2 and starts nothing."
    anchor: "3-2-running-the-helper"
  - id: "R-2"
    kind: requirement
    text: "A helper is configured only by the operator's provider token verb, in an owner-only document under the product home; the committed declaration, personal defaults, team policy and run arguments never name one, and a declaration that tries is refused naming the member."
    anchor: "3-4-who-may-configure-a-helper"
  - id: "I-1"
    kind: invariant
    text: "A token a helper produced is held only as the secret type in memory, for at most its cache lifetime; it is never written to a file, a record, a log or an answer, and the attempt's record names the backend class only, never the argument vector or any output."
    anchor: "3-3-the-token-and-the-cache"
  - id: "R-3"
    kind: requirement
    text: "At most one backend is configured: provider token set refuses when a token file or a helper document exists, and a launch that finds both refuses naming both."
    anchor: "3-1-the-helper-document"
  - id: "V-1"
    kind: verification
    text: "With fixture helpers, a printed token reaches the gateway; a helper that exits non-zero, sleeps past its timeout, prints nothing, prints past 16 KiB or prints two tokens refuses the launch; stderr bytes and the token appear in no file or record; a declaration naming a helper is refused; a cached token is reused within its lifetime and the helper is run again after it."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/provider_token.rs"
---

# 101: A credential helper for the operator's provider token

## 1. Purpose

Spec 042 section 3.2 stores the operator's provider token as
`credentials/claude-code-token` under the product home, mode `0600`, written
once by `provider token set` from standard input
(`crates/statecraft-home/src/provider_token.rs`, `set` and `read`). Spec
051's gateway reads it there at launch
(`crates/statecraft-home/src/confinement.rs`, the call to
`provider_token::read`) and holds it in memory behind the loopback gateway.

That is one more copy of a long-lived credential, on disk, that the operator
must replace by hand after every rotation (`clear`, then `set`). Operators
who already keep it in a password manager or the system keychain have a
command that prints it. Git's credential helpers and container registry
helpers solve the same problem the same way. This spec lets the supervisor
ask that command at launch instead of reading a file.

Running a command is a larger act than reading a file, so this spec is
mostly about who may name the command.

## 2. Territory

`crates/statecraft-home/` (spec 002's): the helper document, running the
helper, the cache, and the refusal in the declaration reader. Also
`crates/statecraft-cli/` (spec 006's): `provider token set --helper` and
what `show` reports. This spec declares no `extends` edge while it is a
draft, because the coupling step refuses a changed path a draft spec owns.
The implementing change, after ratification, declares one additive edge on
each directory, and one on `crates/statecraft-environment/` (spec 002's)
for the declaration refusal of section 3.4.

## 3. Behavior

### 3.1 The helper document

`provider token set --helper [--timeout <duration>] [--cache <duration>] --
<program> [<argument>...]` writes `credentials/claude-code-token-helper.json`
under the product home. The write uses the same discipline as the token
file: an owner-only directory, a `0600` file, a no-replace rename, and no
link followed. The document holds:

| Member | Rule |
|---|---|
| `argv` | The program and its arguments, as given. The program is an absolute path to a regular, executable file; a bare name is refused, since resolving it through `PATH` would let the environment choose it. A program inside a Git work tree is refused, naming the work tree (section 3.4). |
| `timeoutSeconds` | 1 to 60; default 10. |
| `cacheSeconds` | 0 to 3600; default 0, which caches nothing. |

`set` refuses when the token file or the helper document exists, as it
refuses a second token today. `provider token clear` removes whichever is
present. `provider token show` answers which backend is configured, `file`
or `helper`, or none. It never runs the helper and never prints the
document's `argv`. A launch that finds both files refuses with exit 2,
naming both. Neither is preferred.

The document is read like the token file: no link followed, refused unless
it is an owner-only regular file, and refused unless it validates as
above. A document that fails any of these refuses the launch with exit 2,
as an unsafe token file does.

### 3.2 Running the helper

Where the launch reads the token today, a configured helper is run instead:

1. **No shell.** `argv[0]` is executed with `argv[1..]` as its arguments.
   Nothing is interpolated, expanded or split.
2. **Its environment** is the one `statecraft-cli` was started with. A
   helper is the operator's own program and may need the operator's
   session, agent socket or keychain access. It is given nothing this
   product creates: no attempt token, gateway address or per-run directory.
   The helper runs before the gateway opens.
3. **Its working directory** is the product home. Standard input is empty.
4. **Standard error** is connected to the null device. It is never read,
   recorded or shown, since a failing helper may print what it was asked
   for.
5. **Standard output** is read up to 16 KiB. One byte more is a refusal.
6. **The helper runs in its own process group.** At `timeoutSeconds` the
   group is killed and the launch refused.
7. **The output is a token** when spec 042's validation accepts it: UTF-8,
   trimmed, not empty, at most 4096 bytes, printable ASCII with no
   whitespace inside. Output of two lines is therefore refused, not split.

Every refusal is exit 2 with one of `token-helper-unsafe`,
`token-helper-spawn`, `token-helper-timeout`, `token-helper-exit` (with the
exit status), `token-helper-empty`, `token-helper-too-long` or
`token-helper-malformed`. No refusal quotes standard output, and the launch
starts nothing. As with an absent token (spec 042 section 3.2 rule 3),
nothing falls back to the other backend or to the operator's own login.

### 3.3 The token and the cache

The output becomes the secret type of spec 046 as soon as it is read. The
buffer it was read into is zeroed. From there the token is used exactly as
a stored one: the gateway holds it (spec 051 section 3.1), or a witnessed
attempt places it in the child's environment (spec 051 section 3.4), with
the residual spec 042 section 3.2 rule 4 already states.

With `cacheSeconds` above zero, the supervisor process keeps the token in
memory, as the secret type, for that long after the helper exited, and a
launch within that time uses it without running the helper. The cache is
never written anywhere. It ends with the process, so it helps only a
process that launches more than once. A refused launch clears it.

The attempt's launch record names the backend as
`credentialBackend: "file"` or `"helper"`. It names nothing else about it:
no program, no argument, no duration and no output. An argument may name a
vault item, and the class is what a reader of the record needs.

### 3.4 Who may configure a helper

A helper runs with the operator's authority, outside the confinement, at
every launch. Whoever names it chooses a program the supervisor runs as
the operator. So it is named in one place, the product home, which the
confinement keeps from every child (spec 004 section 3.18, spec 042 section
3.2), and by one act, the operator's `provider token set --helper`.

The layers of spec 002 section 3.16, each refused:

- **The committed declaration** (`.statecraft/environment.json`). A
  checked-out repository is whatever its last commit made it. If it could
  name a helper, cloning a repository and running `run` would execute a
  program of the repository's choosing with the operator's credentials and
  login session. Spec 002 section 3.12 already keeps secrets and
  machine-specific absolute paths out of the declaration, and a helper is
  both in effect. The declaration reader refuses a project block with a
  `tokenHelper` member, or a `requirements` or `overrides` key
  `provider-token-helper`, naming it. It never ignores one, so a
  repository that tries is told.
- **Personal defaults** (`home.json`). It is a flat map of strings
  (`crates/statecraft-home/src/home.rs`, `Personal`), and an argument vector
  does not fit it. One place to look is easier to audit than two.
- **Team policy.** It is remote, and a remote party choosing a local
  program has the same problem as the repository.
- **A run argument.** No verb but `provider token set` takes a helper. An
  orchestrator that composes `run` arguments, such as spec 083's loop
  driver, must not be able to name one.

The program itself must not live in a Git work tree. Otherwise a
repository could rewrite the program the operator named, and the first
rule would hold in name only. `set` refuses such a path, and the launch
checks again, because a work tree can appear around a path after `set`.

### 3.5 The amended specs

- **Spec 042 section 3.2 rule 1**: the token is provisioned once as a file
  or once as a helper. **Rule 2**: the supervisor reads the file or runs
  the helper; the token still reaches the child only as that rule and spec
  051 say.
- **Spec 051 section 3.1**: "the operator's token read from spec 042's
  store" means read from the configured backend.
- **Spec 002 section 3.16**: no layer supplies a token helper, and the
  project block names one more member a reader refuses.

No acceptance command of the amended specs is replaced, so this spec
declares no `amends_verification`.

## 4. Out of scope

- Helpers for any credential other than the provider token: publication
  credentials stay out of the child (spec 004 section 3.6), and the hosted
  credential is spec 038's.
- A helper protocol with input (Git's `get`, `store`, `erase`): the helper
  is asked for nothing and prints one token.
- Refreshing a token mid-attempt. A token is resolved once per launch.
- The Codex adapter's credential document (spec 055), which is a different
  shape.
- Verifying the helper program's identity by digest.

## 5. Resolved decisions

**2026-12-04: the product home is the only place a helper is named.** A
helper is code run with the operator's authority. Of the four layers, only
the product home is written by the operator alone and kept from every
child. A repository naming a helper would turn every checkout into a code
path to the operator's credentials.

**2026-12-04: an absolute path outside any work tree.** A `PATH` lookup lets
the environment choose the program. A path inside a work tree lets the
repository rewrite it. Both would undo the rule above.

**2026-12-04: standard error is discarded, not bounded and kept.** A
helper's diagnostics often echo the item it was asked for, or worse. The
refusal code says which step failed, and the operator can run the helper by
hand to see why.

**2026-12-04: both backends present refuses.** Preferring one would let a
forgotten token file override a rotated helper, or the reverse, silently.

**2026-12-04: the cache is off by default.** A cache lowers the number of
prompts a keychain or password manager shows, but holds the token in memory
longer. The operator opts in, and the cache never outlives the process.

**2026-12-05: what the spec left open, as built.** A launch-time document
or program failure, a program that has gone missing included, is
`token-helper-unsafe`, and its refusal names neither the program nor the
work tree, because a launch's refusal is recorded; only `set`'s answer names
the work tree. A work tree is an ancestor directory holding a `.git` entry,
checked for the path as given and for the file it resolves to. "A refused
launch" is one refused at its admission, where the token is resolved, or
concluded `refused` after it; either drops the home's cached token. The cache
is keyed by the home and the document, so a changed document is not served
an old token. The declaration reader refuses the members of section 3.4, and
the writer refuses to commit a `provider-token-helper` key. The record's
member is `credentialBackend` in the attempt's detail, beside `posture`.

## Verification

Each line is one command, and each names a test the implementing
change adds.

```verify:cli
cargo test -p statecraft-home --locked --lib provider_token::helper
cargo test -p statecraft-cli --locked --test provider_token_helper
```
