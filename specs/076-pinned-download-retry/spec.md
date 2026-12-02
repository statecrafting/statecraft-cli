---
id: "076-pinned-download-retry"
title: "Setup profile revision 30: a pinned tool download retries a transient failure"
status: approved
implementation: pending
created: "2026-12-01"
summary: >
  Amends spec 044's supply-chain jobs and spec 002's setup profile. The four
  jobs of revision 22 download six pinned release archives with curl, and
  curl's own retry covers only 408, 429, 500, 502, 503 and 504. The release
  host has answered HTTP 618, which is none of those, so the job failed in
  under a second and a re-run cleared it. Revision 30 gives every pinned
  download one shared function: at most five attempts with a growing pause,
  retried on a transport failure and on a 408, 429, 5xx or 6xx answer, never
  on any other 4xx, and followed by the same SHA-256 verification as today,
  which is run once and never retried.
amends:
  - "002-environment-lifecycle"
  - "044-supply-chain-profile"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "044-supply-chain-profile"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Every pinned release archive the managed workflow downloads is fetched by one function, written once in the profile and rendered into each step that downloads; no step calls curl for a pinned archive outside it."
    anchor: "3-1-one-function-for-every-pinned-download"
  - id: "R-2"
    kind: requirement
    text: "The function makes at most five attempts. It retries after a transport failure of the classes section 3.2 lists and after an HTTP answer of 408, 429, 5xx or 6xx, pausing 5, 10, 20 and 40 seconds between attempts; any other answer or curl exit fails at once, with no further attempt."
    anchor: "3-2-what-is-retried-and-what-is-not"
  - id: "R-3"
    kind: requirement
    text: "The archive's SHA-256 is verified against the pinned digest once, after the attempt that succeeded, exactly as under revision 22; a mismatch fails the step and is never retried, and no failed attempt's bytes are left on disk or verified."
    anchor: "3-3-verification-is-unchanged"
  - id: "R-4"
    kind: requirement
    text: "Each retried attempt and the final failure are reported on standard error with the URL, the answer or curl exit, and the attempt number; the tools, their versions, their digests and their URLs are revision 29's."
    anchor: "3-4-report-and-what-does-not-change"
---

# 076: Setup profile revision 30: a pinned tool download retries a transient failure

## 1. Purpose

Spec 044 (revision 22) added four jobs that download their tools as release
archives at exact versions and verify each by SHA-256: `supply-chain`
(cargo-deny, cargo-audit, cargo-vet), `workflow-lint` (zizmor), `sg-scan`
(ast-grep) and `secret-scan` (gitleaks). Each download is
`curl -fsSL --retry 3`. curl's `--retry` treats as transient only a timeout,
an FTP 4xx and the HTTP answers 408, 429, 500, 502, 503 and 504; every other
answer of 400 or above ends the command with exit 22 under `--fail`.

The release host has answered HTTP 618. Observed, each in the `supply-chain`
job's install step and each as the single line
`curl: (22) The requested URL returned error: 618`:

- statecraft-cli run 46530829477 (2026-11-30T22:49:22Z): cargo-deny had been
  fetched and verified 38 milliseconds earlier, and the next download failed;
- statecraft-cli run 46545060155, attempt 1 (2026-12-01T00:25:25Z); attempt
  2 passed with no change;
- spec-spine run 46534442869, attempt 1 (2026-11-30T23:12:20Z); attempt 2
  passed with no change.

A required job that fails on a transient answer costs a re-run that a person
has to start, and in the merge queue it removes the entry. The download is
safe to repeat: the bytes are judged by a digest the workflow carries, so a
retry cannot admit anything a first attempt would not.

`--retry-all-errors` is not the fix. With `--fail` it also retries a 404 or a
403, which is a wrong pin or a withdrawn release and should be read at once,
not after a minute of pauses.

## 2. Territory

This spec establishes no new files outside spec 002's directory. It changes
the profile template
`crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml`
(rendered into a target as `.github/workflows/statecraft-ci.yml`), the
profile revision, its obligations and the function's one definition in
`crates/statecraft-home/src/setup.rs`, and the tests under
`crates/statecraft-home/tests/`, all under the `extends` edge on
`crates/statecraft-home/`.

## 3. Behavior

### 3.1 One function for every pinned download

The profile defines one shell function, `fetch <file> <url> <sha256>`, once,
in `setup.rs`, and the renderer writes it into each step of the managed
workflow that downloads a pinned archive: the install step of
`supply-chain`, of `workflow-lint` and of `secret-scan`, and the scan step
of `sg-scan`. The four copies in a rendered workflow are byte-identical. A
job runs on its own runner, so a rendered copy per step is what keeps a job
self-contained; no managed script file is added, and nothing is read from
the candidate that revision 29 did not already read.

Every pinned archive is downloaded by calling it. No step of those jobs
calls curl for a pinned archive in any other way.

### 3.2 What is retried and what is not

The function writes the archive to `<dir>/<file>`, where `<dir>` is the
step's tool directory under `RUNNER_TEMP`, with curl restricted to HTTPS and
TLS 1.2 or later and following redirects as today, a connection timeout of
30 seconds and a total of 300 seconds per attempt. It reads the final HTTP
status and curl's exit, and decides:

| Outcome of an attempt | Decision |
|---|---|
| curl exits 0 and the answer is 2xx | Stop retrying; verify (section 3.3). |
| curl exits 0 and the answer is 408, 429, 5xx or 6xx (618 among them) | Transient: retry. |
| curl exits 0 and the answer is anything else (every other 4xx, such as 403 and 404, a 1xx or a 3xx left unfollowed) | Fail at once. |
| curl exits 5, 6, 7, 18, 28, 35, 52, 55, 56 or 92 (name resolution, connection, a partial transfer, a timeout, a TLS handshake, an empty reply, a send or receive failure, an HTTP/2 stream error) | Transient: retry. |
| curl exits anything else (a malformed URL, a refused protocol, a write failure, a certificate that does not verify) | Fail at once. |

There are at most five attempts. The pauses before attempts two to five are
5, 10, 20 and 40 seconds, so a download that never succeeds spends at most
75 seconds waiting beside its transfers. After the fifth transient outcome
the function fails. A failure is a non-zero return, which ends the step
under the runner's `bash -e`.

### 3.3 Verification is unchanged

After the attempt that succeeded, and only then, the function runs
`sha256sum -c` on the archive against the pinned digest, the command and the
digests of revision 22. A mismatch fails the step. It is never retried: a
host that serves the wrong bytes with a 2xx answer is not a transient
failure, and repeating the download until a digest matches would turn a
check into a search.

An attempt that did not succeed leaves no file: its bytes, an error page
among them, are removed before the next attempt or the failure, and are
never verified, unpacked or executed.

### 3.4 Report and what does not change

Each transient outcome prints one line on standard error naming the URL, the
HTTP answer or curl exit, the attempt number of five and the pause. A
failure prints one line naming the URL and the answer or exit, and whether
it was not retried or was the fifth attempt. A URL of this profile carries
no credential.

The six tools, their versions, their digests and their URLs are revision
29's. So are the jobs, their steps' names, their needs and the checks each
runs. Nothing else in the profile changes, and a target's upgrade from
revision 29 rewrites the workflow and the policy document only.

### 3.5 Observable cases

Each case runs the rendered function as the step's `bash -e` would, with
curl and sleep replaced by recording stand-ins and a real `sha256sum`.

| Case | Required result |
|---|---|
| 618, 618, then 200 with the pinned bytes | Success; three curl calls; pauses of 5 and 10 seconds; the digest verified once. |
| 503, then 200 | Success; two curl calls. |
| curl exit 7, then 200 | Success; two curl calls. |
| 404 | Failure; one curl call; no pause; no file left. |
| 403 | Failure; one curl call. |
| curl exit 3 (a malformed URL) | Failure; one curl call. |
| 618 five times | Failure; five curl calls; pauses of 5, 10, 20 and 40 seconds; no sixth call. |
| 200 with bytes that do not match the digest | Failure by `sha256sum -c`; one curl call; no pause. |
| The rendered workflow | The function's text appears once in each of the four downloading steps, identical; `curl` appears in those jobs only inside it; every revision-22 URL and digest is present. |

## 4. Out of scope

- `cargo install` of spec-spine in `install-spec-spine.sh` and `gate.sh`.
  cargo retries its own network operations (`net.retry`), and no failure of
  it is recorded here.
- The actions the workflow uses (checkout, cache, artifact upload). Their
  transport is GitHub's.
- `scripts/release/install-dist.sh` and the release workflow, which are this
  repository's own and not the profile's.
- Adopting revision 30 in this repository or in any target; each adoption is
  its own change, as for every revision, and each is a change to a target's
  CI files that its owner approves.

## 5. Resolved decisions

**2026-12-01: an explicit loop, not `--retry-all-errors`.** curl's flag
cannot tell a 618 from a 404 once `--fail` has turned both into exit 22, so
it would retry a wrong pin. The loop reads the status itself, which also
keeps the behavior the same across curl versions.

**2026-12-01: 408 and 429 stay retried.** They are the two 4xx answers
`--retry 3` already repeated under revision 22, and both mean "again later".
Every other 4xx fails at once.

**2026-12-01: rendered into each step, not a managed script.** A script
under `scripts/statecraft/` would be a new managed file that each job has to
read at the base or, on adoption, from the candidate, as the gate is. A
function with one definition in the profile and four rendered copies gives
one text to review and adds no file and no read.

**2026-12-01: ratification.** This pull request flips the spec from
`draft` to `approved`. The flip takes effect only through the owner's
approval of the `review-exception` environment on this pull request's run,
which the gate enforces and which is the ratification of record.
This entry records that mechanism; it is not itself evidence of the
approval.

**2026-12-01: choices made in the implementation, which the text left
open.** The function is the constant `PINNED_FETCH` in `setup.rs`, rendered
through the template parameter `ci.fetch`. A failure returns 1 whatever
curl's own exit was, so a step reports one code for a download that did not
succeed. An attempt whose curl exit is not 0 is judged by that exit alone.
Revision 29 is rebuilt in the tests from the workflow template captured byte
for byte from main at 511414b0, under `tests/support/profile-r29/`.

## Verification

Pending ratification and implementation. Each line is one command.

```verify:cli
cargo test -p statecraft-home --test setup_workflows the_pinned_fetch
cargo test -p statecraft-home --test setup_upgrade a_revision_twenty_nine_project_upgrades_to_revision_thirty
```
