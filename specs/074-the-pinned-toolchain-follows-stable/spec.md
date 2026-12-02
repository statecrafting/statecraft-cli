---
id: "074-the-pinned-toolchain-follows-stable"
title: "The pinned toolchain follows stable, and the workspace is clean under it"
status: approved
implementation: complete
created: "2026-11-30"
summary: >
  The repository builds and checks with the exact toolchain
  rust-toolchain.toml names, 1.96.0 since the pin was written. The owner
  directed on 2026-11-29 that the Statecrafting family run the newest stable
  Rust. This spec covers the two source edits the newer clippy requires in
  crates/statecraft-cli, which change no behavior, and states the order: the
  edits land first and pass under both toolchains, then the pin moves in a
  change of its own, because the pin is an authority file. rust-version, the
  floor a consumer needs, does not move.
extends:
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: corrective }
depends_on:
  - "006-command-surface"
---

# 074: The pinned toolchain follows stable, and the workspace is clean under it

## 1. Purpose

`rust-toolchain.toml` pins the toolchain exactly, so a local run and a CI run
disagree about a lint only when the pin changes. The pin has not moved since
it was written at 1.96.0. The owner directed on 2026-11-29 that every
repository of the family run the newest stable toolchain, which on the day
this is filed is 1.100.1.

Measured on 2026-11-30 with 1.100.1 on this workspace at `main`:

- `cargo clippy --workspace --all-targets --locked -- -D warnings` refuses
  two blocks under `clippy::question_mark`, both in `crates/statecraft-cli`:
  `src/manage.rs` (the last arm of the setup argument parser) and
  `tests/json_naming.rs` (the declaration reader);
- with those two rewritten, clippy and `cargo fmt --all --check` are clean
  and `cargo test --workspace --locked` passes.

## 2. Territory

`crates/statecraft-cli/` (spec 006's, extended): the two blocks named above.
`rust-toolchain.toml` is claimed by no spec and stays so (AGENTS.md, "Source
ownership"); this spec states when it moves and does not own it.

## 3. Behavior

### 3.1 The two edits change no behavior

Each block is an `else if let Some(v) = <option> { ... } else { return None;
}` at the end of a chain. It becomes an `else` whose first statement is
`let v = <option>?;`. The function returns `None` for exactly the inputs it
returned `None` for before, and the existing tests of both functions are the
evidence: no test is added, changed or removed.

The edits compile and pass clippy under 1.96.0 as well, so they land before
the pin moves and no commit of `main` is red under the toolchain it names.

### 3.2 The pin moves alone

Changing `rust-toolchain.toml` is an authority change. It lands in its own
pull request after 3.1, containing that file and nothing else, with the
channel set to the newest stable release on the day it is opened. `Cargo.toml`
`rust-version` is the consumer's floor and is not changed by this spec.

### 3.3 Later moves

A later move of the pin is the same two steps: the source edits the newer
lints require, if any, under the owning specs' `extends` edges, then the pin
alone. A move that needs no source edit is the pin's pull request only.

## 4. Out of scope

- `rust-version`. Raising the floor is a promise to consumers and a separate
  decision.
- The toolchain an adopter's rendered profile installs, which reads the
  adopter's own pin.
- Container images named in recorded measurements (`rust:1.96-bookworm` in
  spec 051 and `docs/adoption/`). They are records of what was run.

## 5. Resolved decisions

**2026-11-30: the edits are filed as a spec.** The coupling gate judges every
`crates/**` change against its owning spec, and a lint-driven rewrite is not
a dependency move, so it cannot self-clear. One small spec is cheaper and
more honest than a waiver.

**2026-11-30: acceptance names no version.** It compares the compiler that
runs with the pin file, so it stays true at the next move.

**2026-11-30: ratification.** This pull request flips the spec from
`draft` to `approved`. The flip takes effect only through the owner's
approval of the `review-exception` environment on this pull request's run,
which the gate enforces and which is the ratification of record.
This entry records that mechanism; it is not itself evidence of the
approval.

## Verification

Each line is one command.

```verify:cli
sh -c 'test "$(rustc --version | cut -d" " -f2)" = "$(sed -n "s/^channel = \"\(.*\)\"$/\1/p" rust-toolchain.toml)"'
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all --check
cargo test -p statecraft-cli --locked --test json_naming
```
