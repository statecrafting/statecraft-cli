---
id: "096-attempt-socket-census"
title: "An attempt records the sockets its process group held when the supervisor ended it, and a refused bind names the port's holder"
status: approved
implementation: complete
created: "2026-12-04"
summary: >
  Amends specs 003, 004, 006, 013 and 051. When an attempt ends, the
  supervisor ends the attempt's process group (spec 004, and the completion
  path of pull requests 503 and 508), but nothing records what those
  processes were doing on the network. This spec has the supervisor take a
  socket census of the group's remaining members immediately before it ends
  them, record it on the run record as an evidence record, and render it in
  `run show`; and has a bind to a named port that fails because the address
  is in use name the process that holds it. The census is evidence and never
  fails an attempt. The platform code is copied from the MIT crate
  `listeners` 0.6.1 into `statecraft-adapter`, narrowed to named processes
  and one port, with a provenance file.
amends:
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "006-command-surface"
  - "013-supervised-wire-witness"
  - "051-host-held-provider-credentials"
extends:
  # The census module (copied platform code and its provenance), the
  # supervisor's census before it ends a group, and `Supervised.census`.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter/" }, nature: additive }
  # The provider mapping carries the supervisor's census through unchanged.
  - { spec: "004-execution-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-claude-code/" }, nature: additive }
  - { spec: "055-codex-adapter", unit: { kind: directory, path: "crates/statecraft-adapter-codex/" }, nature: additive }
  # The `socket-census` evidence record and its read.
  - { spec: "003-work-and-run-semantics", unit: { kind: directory, path: "crates/statecraft-run/" }, nature: additive }
  # The gateway's and the witness endpoint's refused binds name the holder.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
  # The launch path appends the record; `run show` renders it.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
# The amended specs are listed in `depends_on` as well, as spec 093 does: here
# `amends` records which owner's required behavior this spec changes, and
# `depends_on` is the schedule `registry plan` reads, which `amends` does not
# order. Each amended spec must be complete before this one is built.
depends_on:
  - "002-environment-lifecycle"
  - "003-work-and-run-semantics"
  - "004-execution-adapter"
  - "006-command-surface"
  - "013-supervised-wire-witness"
  - "051-host-held-provider-credentials"
  - "084-the-run-commits-the-candidate"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Whenever the supervisor ends an attempt's process group, at completion, at the deadline or on a stop, it first takes a socket census of the group's members that remain and returns it with the supervision; the census is taken before any member is signalled."
    anchor: "3-1-when-the-census-is-taken"
  - id: "R-2"
    kind: requirement
    text: "A census entry names protocol, local address, state, pid and process name for each TCP or UDP socket over IPv4 or IPv6 a member holds; a census is one of taken, partial (naming each member it could not read), unavailable (with its reason) or unsupported (with the platform), and an empty list is recorded only for a census that was taken."
    anchor: "3-2-what-a-census-says"
  - id: "R-3"
    kind: requirement
    text: "The census is appended to the run record as an evidence record with subject socket-census for the attempt, before the attempt's outcome record, and run show renders it beside the attempt; a run record without one renders not-recorded."
    anchor: "3-3-the-record-and-run-show"
  - id: "R-4"
    kind: requirement
    text: "A bind the supervisor makes to a named loopback port that fails because the address is in use is refused naming the port and each holder found, by pid and process name, or naming that the holder could not be found and why."
    anchor: "3-4-a-refused-bind-names-the-holder"
  - id: "R-5"
    kind: requirement
    text: "The census and holder code is copied from listeners 0.6.1, narrowed as section 3.5 says, and lives in crates/statecraft-adapter/src/sockets/ beside a PROVENANCE.md naming the upstream repository, tag and commit, retaining the MIT notice verbatim, and listing every change."
    anchor: "3-5-the-copied-code"
  - id: "I-1"
    kind: invariant
    text: "A census never changes an attempt's outcome, its residual, its candidate build or its acceptance: a socket found, a partial census and an unavailable one each leave every other field of the attempt as it would be without the census."
    anchor: "3-6-evidence-not-enforcement"
  - id: "R-6"
    kind: requirement
    text: "A census is one pass over the members' descriptors, never retried; one that has not finished 500 milliseconds after it began is abandoned and recorded unavailable with the reason deadline, and the supervisor proceeds to end the group."
    anchor: "3-6-evidence-not-enforcement"
  - id: "V-1"
    kind: verification
    text: "On macOS and Linux, a session that leaves a descendant listening on a loopback TCP port records a taken census naming that port, the descendant's pid and name, and the attempt's outcome is the one it would be without the census; a census the platform cannot take records unavailable with a reason, never an empty list; a bind to a port another process holds is refused naming that process."
    anchor: "verification"
    inputs:
      - "crates/statecraft-adapter/src/supervisor.rs"
      - "crates/statecraft-home/src/provider_token/gateway.rs"
---

# 096: An attempt records the sockets its process group held

## 1. Purpose

Spec 004 bounds a child and its descendants by the supervisor: a child runs
in its own process group, the group is killed at the deadline, and a process
that survives the kill is a residual (section 3.8). Pull request 503 extended
that to a child that ends by itself: the supervisor asks the group, ends what
answers and returns only then. Pull request 508 made a survivor withhold
spec 084's candidate build.

What the record still cannot say is what a process left running was doing.
A server or a watcher a session started is ended correctly and leaves no
trace of the port it listened on or the connection it held. An operator
reading `run show` after an attempt that left a dev server running sees that
the group was ended, not that something was serving on `127.0.0.1:5173`.

The same gap shows at a bind. The gateway (spec 051) and the witness
reservation (spec 013) bind loopback ports. A bind to a named port that
fails today reports only the error kind; the operator has to find the
holder themselves.

The owner decided on 2026-12-04 to copy the platform parts of the MIT crate
`listeners` rather than depend on it (section 5).

## 2. Territory

- `crates/statecraft-adapter/` (spec 004): a new module
  `src/sockets/` holding the copied platform code and its `PROVENANCE.md`,
  and the supervisor's call to it before it ends a group. The census is a
  value the supervisor returns in `Supervised`; the adapter writes no record.
- `crates/statecraft-run/` (spec 003): the `socket-census` evidence record
  and the fold that reads it.
- `crates/statecraft-home/` (spec 002): the gateway's bind
  (`provider_token/gateway.rs`) and the witness admission's reservation
  (`witness.rs`) name a holder on a refused bind.
- `crates/statecraft-cli/` (spec 006): `run show` renders the census, and the
  launch path appends the record.

No new crate, verb or flag.

The implementation pull request declares the `extends` edges for these
units: a draft that carries them would make the gate refuse every change to
those crates until ratification.

## 3. Behavior

### 3.1 When the census is taken

The supervisor ends an attempt's process group on three paths: at the
deadline, on a stop its caller asks for, and after the leader ends by itself
(`end_group`, pull request 503). On each, immediately before the first signal
is sent to the group, it takes one census of the group's members.

A census is taken only when something remains to be signalled. When the
group is already gone (`end_group` finds no member within its settle time),
the census is `taken` with no members and no sockets, because the absence of
a member was established, not assumed.

The members are the processes whose process group is the attempt's: on macOS
`proc_listpids` with `PROC_PGRP_ONLY`, on Linux every `/proc/<pid>/stat`
whose `pgrp` field is the group. A descendant that left the group with
`setsid` or `setpgid` is not a member, is not counted, and is outside the
census exactly as it is outside spec 004's kill. That limit is stated in the
rendering (section 3.3), not hidden.

The leader of a completed attempt has exited by the time the group is asked,
so its own sockets are closed and never in the census. The census describes
what the attempt left behind, which is the question.

### 3.2 What a census says

A census has a state and, when taken or partial, a list of entries. Each entry:

| Field | Value |
|---|---|
| `protocol` | `tcp` or `udp` |
| `localAddress` | IP and port, IPv4 or IPv6 |
| `state` | the TCP state word (`listen`, `established`, ...); `unknown` for UDP, which has none |
| `pid` | the member that holds the socket |
| `processName` | the member's name as the platform reports it, lossily decoded |

The list is ordered by pid, then protocol, then local address, then state, so
the same sockets produce the same bytes. Only TCP and UDP over IPv4 and IPv6
are listed. Unix-domain sockets, raw sockets and the remote address are not
(section 4).

The states:

| State | Meaning |
|---|---|
| `taken` | Every member was read. The list may be empty, and then it says no member held a socket. |
| `partial` | At least one member could not be read; each is named by pid with the reason. The list holds what the readable members held. |
| `unavailable` | No census could be taken; the reason is recorded (the member listing failed, the socket tables could not be read). Never rendered as an empty list. |
| `unsupported` | The platform is neither macOS nor Linux; the platform is recorded. |

A process that exits between the member listing and the read of its sockets
is recorded as `exited` among the unread members, and does not make the
census `partial` on its own.

### 3.3 The record and run show

The caller that records the attempt's outcome appends the census as a run
record entry of kind `evidence`, subject `socket-census`, for the attempt,
before the outcome record, so the outcome's chain position follows it. One
attempt has at most one. The detail carries the state, the reason where there
is one, the unread members, the entries, the group id, and the path that took
it (`completed`, `deadline` or `stopped`).

`run show` renders it beside the attempt: one line per entry, the state when it
is not `taken`, and the fixed note that only members of the attempt's process
group are counted. An attempt with no census record renders `not-recorded`,
never an empty list: a record written before this spec has none.

A judge session (spec 082) supervised by the same function receives the
census in its `Supervised` value. Recording it on the review record is spec
082's and is not specified here.

### 3.4 A refused bind names the holder

Two binds in the supervisor's process take a port that is not chosen by the
kernel at the moment of the bind: the witness sidecar's reserved endpoint,
released by the child's admission before the sidecar binds it (spec 013
section 3.3), and the gateway's port in a debug build named by
`STATECRAFT_TEST_GATEWAY_PORT` (spec 051, spec 040's differential tests).
Every other bind measured here asks for port 0 and cannot find it held.

When such a bind fails with the address in use, the refusal names the port and, for each
process holding a TCP socket bound to it on a loopback or wildcard address,
the pid and process name. When no holder is found the refusal says so and
why (`not-visible`: the holder may belong to another user; `unavailable`:
the tables could not be read). The refusal keeps its existing exit code and
refusal kind; only its text and its detail gain the holder.

This is a lookup on the bind's own failure, not a check before it. A check
before the bind would race the bind it guards and could name a holder that
is gone, or miss one that arrives.

### 3.5 The copied code

The census and the holder lookup are copied from `listeners`
(`https://github.com/GyulyVGC/listeners`), tag `v0.6.1`, commit
`70d169cef80f2dcbc80759a37045a7889fa9f473`, MIT, copyright 2024 Giuliano
Bellini, files `src/platform/macos/*` and `src/platform/linux/*`. What each
technique is, as read at that commit:

- **macOS.** `proc_listpids(PROC_ALL_PIDS)` lists every process;
  `proc_pidinfo(pid, PROC_PIDLISTFDS)` lists a process's descriptors, filtered
  to `PROX_FDTYPE_SOCKET`; `proc_pidfdinfo(pid, fd, PROC_PIDFDSOCKETINFO)`
  reads the socket's family, protocol, local address and, for TCP, its state;
  `proc_name` and `proc_pidpath` name it. Without privilege `proc_pidinfo`
  succeeds only for the caller's own user's processes; upstream treats a
  failure as "no sockets" (`unwrap_or_default`).
- **Linux.** `/proc/net/tcp`, `tcp6`, `udp` and `udp6` give local address,
  state and socket inode per socket; each `/proc/<pid>/fd/*` link of the form
  `socket:[<inode>]` maps an inode to a process, named from
  `/proc/<pid>/stat`. A process whose `fd` directory cannot be read (another
  user's, without privilege) is skipped silently.

Limits read from upstream that this spec does not inherit silently:

1. A socket shared by several processes (inherited across `fork`) maps to
   one process in upstream's inode map, whichever was read last; the port
   lookup returns the first match. This copy records every member holding
   the inode, each as its own entry.
2. A process name that is not UTF-8 makes upstream's macOS path drop the
   socket; its Linux path decodes lossily. This copy decodes lossily on both
   and never drops an entry for its name. The executable path is not
   recorded.
3. Upstream reads `/proc/net/*`, the reader's network namespace. This copy
   reads `/proc/<member>/net/*`, the member's, so a member in another
   namespace is described by its own tables.
4. A failure to read is not "nothing found": every failure upstream swallows
   becomes an unread member or an `unavailable` census here (section 3.2).

The copy is narrowed to two functions: the sockets held by a given set of
pids, and the holders of a given local TCP port. Upstream's whole-system
`get_all` is not kept. The macOS member set comes from `PROC_PGRP_ONLY` rather
than `PROC_ALL_PIDS`; the holder lookup is the one whole-system scan, and is
bounded to processes the supervisor's user can read. Upstream's `rustix`
calls on Linux are replaced by `std::fs`, so the crate takes no new
dependency; the macOS `extern` declarations and `#[repr(C)]` structures are
kept as upstream wrote them, under an item-level `#[allow(unsafe_code)]` on
the module, as the boundary probe's is.

`crates/statecraft-adapter/src/sockets/PROVENANCE.md` records the repository,
tag, commit, the file list, the MIT notice verbatim, and each change above. A
later copy from a newer upstream is its own change with its own provenance
entry.

### 3.6 Evidence, not enforcement

The census never fails an attempt. A socket found, a listener on a wildcard
address, a census that is partial or unavailable: none changes the outcome,
the residual of spec 004 section 3.8, spec 084's candidate build or spec
005's acceptance. A survivor withholds the build because of pull request 508's
rule, which this spec does not touch. Whether a socket should ever be a
reason to refuse is a later spec's to decide, on evidence this one gathers.

The census adds bounded time before the kill. It is one pass over the
members' descriptors; it is not retried, and a census that cannot finish in
500 milliseconds is recorded `unavailable` with the reason `deadline` and the
supervisor proceeds to the kill.

### 3.7 Observable negative cases

| Case | Required behavior |
|---|---|
| The platform is neither macOS nor Linux | Census `unsupported`, naming the platform. The attempt is unaffected. |
| A member runs as another user | It is named among the unread members; census `partial`. |
| The socket tables cannot be read | Census `unavailable` with the reason; never an empty list. |
| A record written before this spec | `run show` renders `not-recorded`. |
| A bind to a port held by a process of another user | Refused naming the port and `not-visible`. |

## 4. Out of scope

- Sampling sockets while an attempt runs, or watching connections over time.
- Remote addresses, Unix-domain sockets and raw sockets.
- Any refusal or acceptance rule based on the census.
- Descendants that left the process group (spec 004's bound, unchanged).
- Platforms other than macOS and Linux.

## 5. Resolved decisions

**2026-12-04: copy, not depend.** The owner decided to copy the macOS and
Linux parts of `listeners` 0.6.1 rather than take it as a dependency: the
needed surface is two narrow queries, upstream's error handling swallows the
failures this spec must record, and a copy is reviewed once and pinned by its
provenance file.

**2026-12-04: the existing adapter crate owns it.** The supervisor that knows
the process group is in `statecraft-adapter`, and `statecraft-home` already
depends on it for the bind refusals. A new crate would need its own owning
spec for two internal functions.

**2026-12-04: lookup on failure, not preflight.** Section 3.4: a check before
the bind races it.

**2026-12-04: census before the kill.** After the kill the sockets are closed,
and there is nothing left to describe.

**2026-12-05: what the census read chose where section 3 was silent.** A
member whose socket tables cannot be read makes the whole census
`unavailable` (section 3.2's wording), while a member whose descriptors
cannot be read is an unread member. A name the platform cannot report is
`unknown`.

**2026-12-05: the macOS read accepts only a whole answer.** `proc_pidfdinfo`
is accepted only when it filled the whole structure, and `proc_listpids` and
`proc_pidinfo` read only the entries the second call filled. Upstream
accepted any non-negative answer, which could read a partly unwritten
structure as a socket. `PROVENANCE.md` lists each as a correction.

**2026-12-05: the witness endpoint's refusal is learned by a second bind.**
The sidecar endpoint is first bound by the self-test's probe, a confined
child that reports only `sidecarEndpointBind: false`, not why. On that
failure, and only then, the supervisor binds the endpoint itself: an
address-in-use answer names the holders as section 3.4 says; any other
answer leaves the refusal unchanged. The admission is already refused, so
the second bind races nothing the product relies on.

**2026-12-05: a census record that cannot be appended is not a refusal.** A
refusal could change the outcome (I-1). The chain that refused the census
refuses the outcome after it, and that failure is the one reported.

**2026-12-07: spec 040's suite reads the census pid by meaning.** The census
record names the provider's pid as its group and, where the provider exited
before its sockets were read, as an unread member, so spec 040's differential
suite could not compare it byte for byte. The owner decided on 2026-12-07 to
admit it as a value compared by meaning; spec 117 states the rule. Nothing
here changes for it.

**2026-12-05: what the supervisor chose where section 3 was silent.** A
spawn the caller's watch refuses is ended as a stop, so it is censused on
the `stopped` path. A confined child cannot bind a listener (spec 004
section 3.18), so V-1's listening descendant is exercised through the
supervisor with no confinement, and the record and its rendering through
the record and `run show` directly.

**2026-12-08: the Codex suite reads the census group by meaning.** The
Codex adapter's pass of spec 004's row 7 compares two supervisions whole,
and each now holds a census naming its own group. The owner decided on
2026-12-08 to admit the group as a value compared by meaning; spec 132
states the rule. Nothing here changes for it.

**2026-12-23 (implementation): the free-endpoint case uses port 0.** The R-4
test asked for the endpoint's own port again right after releasing it. A child
that another test forks holds a copy of the socket until it execs, so that port
can stay in use for a moment. The code is unchanged: its answer was true then.

## Verification

V-1 is one procedure over the whole spec, run on macOS and on Linux. A session
leaves a descendant listening on a loopback TCP port, and the run record is
read back: the census is `taken` and names that port, the descendant's pid and
its name (sections 3.1 to 3.3), and the attempt's outcome matches a control
run with the census disabled (section 3.6). A census whose socket tables are
made unreadable records `unavailable` with its reason, never an empty list
(section 3.7). A bind to a port another process holds is refused naming that
process (section 3.4). The commands are written with the implementation,
because the tests they name do not exist before it.

Each line is one command. The supervisor and census lines run on macOS and
on Linux; the constructed-`/proc` tests exercise the Linux traversal on
either.

```verify:cli
cargo test -p statecraft-adapter --locked --lib census_
cargo test -p statecraft-adapter --locked --lib holder_
cargo test -p statecraft-run --locked --lib census_
cargo test -p statecraft-home --locked --lib holder_
cargo test -p statecraft-cli --locked --lib census_
```
