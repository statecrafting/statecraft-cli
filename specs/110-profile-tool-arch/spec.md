---
id: "110-profile-tool-arch"
title: "Setup profile revision 35: every pinned tool is the build for the runner's architecture"
status: approved
implementation: complete
created: "2026-12-05"
summary: >
  Amends specs 002, 044 and 086. The managed workflow downloads six pinned
  tools, and every download is the Linux x86-64 build. Revision 33 let a
  project declare its runner, and the platform repository runs on
  self-hosted Linux ARM64 runners: there the supply-chain, workflow-lint,
  sg-scan and secret-scan jobs install an x86-64 binary that cannot execute.
  Revision 35 selects each tool's build from the runner's machine, x86_64 or
  aarch64 on Linux, each pinned by its own SHA-256 and verified exactly as
  today. cargo-vet publishes no aarch64 Linux build, so there it is built
  from its crates.io source, itself pinned by SHA-256, with its own
  lockfile. Any other machine fails the step by name before it downloads.
amends:
  - "002-environment-lifecycle"
  - "044-supply-chain-profile"
  - "086-declared-runner"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: corrective }
depends_on:
  - "002-environment-lifecycle"
  - "044-supply-chain-profile"
  - "076-pinned-download-retry"
  - "086-declared-runner"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Each step that downloads a pinned tool reads the runner's machine once, before any download, and selects for every tool it installs the build section 3.2 names for that machine: Linux x86_64 or Linux aarch64, each with its own URL and its own pinned SHA-256, fetched and verified by revision 30's one function."
    anchor: "3-1-one-selection-per-step"
  - id: "R-2"
    kind: requirement
    text: "On any machine other than Linux x86_64 and Linux aarch64 the step fails before it downloads anything, with a message that names the machine it read and the two it supports; no build is guessed and nothing unverified is run."
    anchor: "3-1-one-selection-per-step"
  - id: "R-3"
    kind: requirement
    text: "On Linux aarch64, cargo-vet 0.10.3, which publishes no aarch64 Linux build, is built from its crates.io source package, fetched by the same function and verified against its pinned SHA-256, with cargo install --locked from that package and its own lockfile, and only when supply-chain/config.toml is present; absent, nothing is built and the vet step reports not-configured as before."
    anchor: "3-3-cargo-vet-on-aarch64"
  - id: "I-1"
    kind: invariant
    text: "On Linux x86_64 every tool is revision 34's: the same version, URL, digest and extracted member; the tool versions are unchanged on both machines."
    anchor: "3-2-the-builds"
  - id: "R-4"
    kind: requirement
    text: "The remote obligation of a declared runner (spec 086 section 3.3) states Linux on x86-64 or aarch64 instead of Linux on x86-64, and every plan carries a revision 35 line among its obligations; a revision 34 project upgrades in one ordinary plan, and the managed workflow is the only template revision 35 changes."
    anchor: "3-4-what-the-plan-says-and-the-upgrade"
  - id: "V-1"
    kind: verification
    text: "The rendered workflow holds the selection once in each of the four downloading steps; run as the step runs it, Linux x86_64 fetches the x86_64 URLs and Linux aarch64 the aarch64 URLs with the digests of section 3.2, and any other machine fails naming it with no download; on aarch64 the cargo-vet source is fetched and built only with supply-chain/config.toml present; every fetch line carries a 64-digit digest; the obligation names aarch64; a revision 34 project upgrades and changes only the workflow."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
---

# 110: Setup profile revision 35: every pinned tool is the build for the runner's architecture

## 1. Purpose

Spec 044 (revision 22) added four jobs that install their tools from release
archives at exact versions, each verified by SHA-256: `supply-chain`
(cargo-deny, cargo-audit, cargo-vet), `workflow-lint` (zizmor), `sg-scan`
(ast-grep) and `secret-scan` (gitleaks). Spec 076 (revision 30) put every
such download through one function. Each archive is the Linux x86-64 build,
because every job ran on `ubuntu-latest`.

Spec 086 (revision 33) made the runner a parameter, `ci.runner`, and its
obligation says the runner must be Linux on x86-64. The statecraft platform
repository declares `[self-hosted, Linux]`, and its runners are Linux ARM64.
There the four jobs download an x86-64 binary, verify it, and fail when it
does not execute. The obligation is true and the project cannot meet it
without giving up its runners.

## 2. Territory

This spec establishes no file. It changes the template
`crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml`
(rendered as `.github/workflows/statecraft-ci.yml`), the revision, its
obligations and the selection's one definition in
`crates/statecraft-home/src/setup.rs`, and the tests under
`crates/statecraft-home/tests/`, all under the `extends` edge on
`crates/statecraft-home/`.

Nothing else downloads a binary. `install-spec-spine.sh` and `gate.sh`
build spec-spine with `cargo install`, and the spec-spine cache key already
names `runner.arch`; the AI review installs its CLI from npm; `preflight`
and the other jobs download nothing. None of them changes.

## 3. Behavior

### 3.1 One selection per step

The profile writes one selection, rendered into each of the four downloading
steps after the fetch function and before the first download. It reads
`uname -s` and `uname -m` once and sets the machine the step installs for:

| `uname -s` `uname -m` | machine |
|---|---|
| `Linux` `x86_64` | `x86_64` |
| `Linux` `aarch64` | `aarch64` |
| anything else | the step fails with exit 2 |

The failure is one line on standard error naming the pair it read and the
two it supports, for example `the pinned tools of profile github-actions-rust
have Linux x86_64 and aarch64 builds only; this runner is Darwin arm64`. It
comes before any download. `runner.arch` is not read: the machine the
commands run on is the fact the binary has to match.

### 3.2 The builds

Every tool's version is revision 34's. For each machine the step fetches the
archive below with the digest below, through revision 30's function, and
extracts the same member as today from the archive for that machine.

| Tool | `x86_64` build, SHA-256 | `aarch64` build, SHA-256 |
|---|---|---|
| cargo-deny 0.20.2 | `x86_64-unknown-linux-musl`, `9f12ed4c49936e09b48bf862b595cde2fe64fcbd9d74dfacac6131ca824c8d5f` | `aarch64-unknown-linux-musl`, `995c82be0defc7a025cae49a2aa2644ce8245c9a3318fc4103907c6a285e8c7d` |
| cargo-audit 0.22.2 | `x86_64-unknown-linux-musl`, `7fb9497f8594b389e5fce5ef9b92db08432996895b2e0c5a0167a69ed445c428` | `aarch64-unknown-linux-gnu`, `c6603814ddaa45e51263dafd31c0ac98808f688d26f7395804f9670b0fd599dd` |
| cargo-vet 0.10.3 | `x86_64-unknown-linux-gnu`, `e83878b80913fbe43629c28768e14ab51f4e86a4ba8f9dd08cc25b8dbc503c19` | none published; the crates.io source, section 3.3 |
| zizmor 1.31.1 | `x86_64-unknown-linux-gnu`, `d185f726bdaf92df78273217dfdd24ebcd6b0ef48cf3ce776ff5762b6e138c99` | `aarch64-unknown-linux-gnu`, `37eebbd5762a44f262d94875431b14a6d2402991e90a685113ea97b8b41be833` |
| ast-grep 0.51.0 | `x86_64-unknown-linux-gnu`, `a7eead5552d3a8daad70f5d50d935da44bd0c138e946b5b0a96b1d38169fa639` | `aarch64-unknown-linux-gnu`, `73af0ebe5958acee012754a5b2826a186580ef83333092408a7a01096fc30b8b` |
| gitleaks 8.30.1 | `linux_x64`, `551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb` | `linux_arm64`, `e4a487ee7ccd7d3a7f7ec08657610aa3606637dab924210b3aee62570fb4b080` |

The `x86_64` column is revision 34's, URL for URL. The URLs are each
release's own asset of that name. cargo-audit's aarch64 build is `gnu`
because the release publishes no aarch64 `musl` build.

### 3.3 cargo-vet on aarch64

cargo-vet 0.10.3 publishes Linux builds for x86-64 only. On `aarch64`, and
only when `supply-chain/config.toml` is present, the install step fetches
`https://static.crates.io/crates/cargo-vet/cargo-vet-0.10.3.crate` through
the same function, verified against
`173c2501643f10d4b4f1157da393d9dedb9c288f2ec8687c08bd5b71f89478d6` (the
checksum crates.io records for that version), unpacks it, and runs
`cargo install --locked --path` on it into the step's tool directory. The
package's own `Cargo.lock` fixes every dependency and its checksum. The
build runs after the candidate's cargo configuration is removed, as every
supply-chain tool does.

Without `supply-chain/config.toml` the vet step reports `not-configured` and
never runs cargo-vet, so nothing is fetched or built for it.

### 3.4 What the plan says and the upgrade

The obligation of spec 086 section 3.3 states, in its first item, Linux on
x86-64 or aarch64, because revision 35's pinned tools have both builds. Every
plan carries a `revision 35:` line among its obligations, as each revision
before it does. It changes no required remote check and no branch-protection
authority.

The managed workflow is the only template revision 35 changes. A revision 34
project upgrades in one ordinary plan: the workflow is replaced, every other
managed file keeps its bytes apart from the revision it names, and a
recorded parameter is kept.

## 4. Out of scope

- Other operating systems and 32-bit machines. They fail by name (section
  3.1).
- Newer tool versions. A version change is its own revision.
- Building any other tool from source. Each has a published aarch64 build.

## 5. Resolved decisions

**2026-12-05: cargo-vet is built from pinned source on aarch64, not refused.**
The alternative is to fail the supply-chain job on aarch64 by name. That
would leave an ARM64 project with a required check it cannot pass for a tool
it may not even configure, which is the defect this spec removes. Building
from the crates.io package pins the bytes compiled exactly as an archive's
digest pins the bytes run, and the package's lockfile pins each dependency's
checksum, so nothing unverified enters. The build is skipped when the
project has no `supply-chain/config.toml`, the one case in which cargo-vet
never runs.

**2026-12-05: the machine is read with `uname`, not `runner.arch`.** The
step's commands run on the machine the binary must match; reading it there
needs no expression in the workflow and fails closed on a machine the
profile does not know.

**2026-12-05: where each digest came from.** Each `aarch64` digest is the
SHA-256 of the asset downloaded on 2026-12-05, and each equals the digest
GitHub records for that release asset. cargo-deny's also equals its
published `.sha256` file, and gitleaks' its published checksums file; the
cargo-vet crate's equals the checksum crates.io records.

**2026-12-05: implementation.** The selection is one constant,
`RUNNER_ARCH` in `setup.rs`, rendered by the template parameter `ci.arch`
after `{{sc:ci.fetch}}` in each of the four steps; each step then holds one
`case "$arch"` with an `x86_64)` and an `aarch64)` branch, one `fetch` line
per file. The failure exits 2, the family's refusal code, because the
runner is a precondition the operator supplies. The cargo-vet package is
unpacked with `tar` and built with `cargo install --locked --path
<package> --root <tool dir>/cargo-vet-build`, and the binary is copied into
the tool directory the step already puts on the path; this recipe was run
on 2026-12-05 against the pinned package and installed `cargo-vet 0.10.3`.
Spec 044 section 3.1 asks a `cargo install` of a tool for `--locked` and an
exact `--version`; cargo refuses `--version` beside `--path`, so here the
exact version is the package the digest pins, which is stricter than a
version a registry resolves.

Spec 086 section 3.4 recovers a hand-edited runner by rendering the recorded
revision from the templates the product holds, and revisions 32 to 34
rendered the CI workflow from the template revision 35 replaces. That
template is retained, byte for byte, as
`crates/statecraft-home/profiles/retained/github-actions-rust-r34-statecraft-ci.yml`
(`CI_WORKFLOW_BEFORE_ARCH`), and the recovery renders a recorded revision
before 35 from it, so a project at revision 32, 33 or 34 whose workflows
were edited in `runs-on` and comment lines is still recovered. The tests
read revision 34's workflow from the same file.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --test setup_workflows the_pinned_tools_are_the_build_for_the_runner
cargo test -p statecraft-home --test setup_workflows the_pinned_fetch
cargo test -p statecraft-home --test setup_upgrade a_revision_thirty_four_project_upgrades_to_revision_thirty_five
```
