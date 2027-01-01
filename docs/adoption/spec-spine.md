<!-- Governed by D-06 in docs/decisions/00-founding-decisions.md; claimed by no spec. -->

# Producer adoption ledger: spec-spine

One entry per adopted spec-spine release, newest last. `D-06` in
`docs/decisions/00-founding-decisions.md` is the stable decision this ledger
serves; this file is where each application of it is recorded. Spec `001`
section 3.13 states why the two are separate files.

**The pin itself is not stated here.** `required_version` in
`spec-spine.toml` is the single stated source of the CLI pin, and the linked
library's exact version is `[workspace.dependencies]` in the root
`Cargo.toml`. An entry records what was adopted and why; it never replaces
reading those two files.

## How an entry is written

- **Heading:** `### YYYY-MM-DD: <release>`. The CLI pin and the linked core
  move together in one change: `D-06` as amended on 2026-09-24 makes them one
  producer identity (H-3 (a)).
- **One identity, the release.** The tag and its target revision, then under
  it each artifact's evidence: registry checksum, `.cargo_vcs_info.json`
  revision and `dirty` flag, source-tree comparison, and the CLI's install
  digest with toolchain. Every artifact must name the same revision; one that
  does not refuses the adoption.
- **The review `D-06` requires:** the bypass floor compared, coupling over
  merged ranges, exit codes, the hook-read report text, the re-index shape.
- **Evidence kinds kept apart:** the producer's evidence, this repository's
  qualification, and what neither qualifies.
- **What the entry does not do,** and the consequence if the adoption is
  rejected.

An adoption change edits this file, `spec-spine.toml`, the root `Cargo.toml`
and `Cargo.lock` when the library moves, and the regenerated shards. None of
those is claimed by a spec, so the change couples without a spec edit or a
waiver. A change that must also alter code or a spec's requirements because the
release changed behavior is not only an adoption, and carries that spec's
authoring edit as usual.

## Preparing the judge for a pin move

A consented pin move (`init plan <path> --spine '=X.Y.Z'`, spec 033) is judged
by a binary that reports the requested version, and the plan never installs
one. `make tools` is not that binary: it installs the version
`spec-spine.toml` pins now, which is the pin being moved. The sequence:

```sh
cargo install spec-spine-cli --version '=X.Y.Z' --locked --root <scratch>
STATECRAFT_SPEC_SPINE=<scratch>/bin/spec-spine statecraft-cli init plan <path> --spine '=X.Y.Z'
STATECRAFT_SPEC_SPINE=<scratch>/bin/spec-spine statecraft-cli init apply <path> --spine '=X.Y.Z' --plan <identity>
make tools
```

`<scratch>` is outside the repository, so the repository-local `.bin` copy
keeps matching the committed pin until the apply moves it; `make tools` then
installs the new pin there. The refusal for a missing judge names the first
two commands.

## Constraint history relocated from the decision record

Rows `C-01` and `C-02` of the decision record's section 2 were restated on
2026-09-24 as rules that do not name a release. Their dated history, as it
stood, is kept here verbatim.

| ID | Constraint history (verbatim, as of 2026-09-24) |
|---|---|
| C-01 | **2026-09-24:** the binary is **0.25.0**, at the same repository-local path, adopted under `D-06`'s entry of that date. **2026-09-23:** the binary is **0.23.0**, at the same repository-local path, adopted under `D-06`'s entry of that date; the rest of this row is unchanged. **2026-09-17:** the binary this corpus is compiled, linted and pinned against is **0.20.0**, installed at the repository-local `.tooling/bin/spec-spine`. The shared `~/.cargo/bin/spec-spine` is no longer this repository's binary and is not consulted by `make`. Until 2026-09-16 the row read 0.18.0 at the shared path. |
| C-02 | **2026-09-24:** 0.24.0 and 0.25.0 are released and 0.25.0 is adopted (`D-06`); 0.24.0 never was. **2026-09-23:** 0.21.0 and 0.23.0 are released and 0.23.0 is adopted (`D-06`); 0.21.0 never was, and 0.22.0 was prepared but never tagged or published (crates.io lists 0.21.0 then 0.23.0). The rule below still holds: unreleased producer work is never described here as available. **2026-09-17:** 0.19.0 and 0.20.0 are both released and 0.20.0 is adopted (`D-06`). The development checkout at `~/DevWork/spec-spine` is ahead of both and sits on an unmerged branch; **no feature of that tree may be described here as available**, which is the part of this row that did not change. The rule is about unreleased work, not about 0.19.0 in particular. |

## Entries

The three entries below were written under `D-06` in the decision record and
were relocated here verbatim on 2026-09-24. A relative phrase in them such as
"the 0.23.0 entry above" still refers to the entry above it in this file.

**2026-09-17: the pin moves to `=0.20.0`.** The floor was reviewed before the pin
moved, because this row is the reason to review it.

- `DEFAULT_BYPASS_PREFIXES` is **byte-identical** between `v0.18.0` and
  `v0.20.0`: the same thirteen entries in the same order.
- `spec-spine config show`, which prints the merged and attributed floor the gate
  actually matches on, differs between the two versions only by the pin line
  itself and a new, empty `[coverage] governed_scope` block.
- The one coupling change that widens what the gate asks about is spec 078's
  governed scope, and it is **inert while `governed_scope` is empty**, which it
  is here. The code takes the empty-scope path, which is the 0.18.0 behaviour.
- Spec 092 makes the gate **stricter**, not looser: diff membership is completed
  from `git diff --name-status`, so a mode-only or binary change is judged rather
  than silently dropped. A floor review is about paths escaping judgement; this
  is a path that stops escaping.
- Measured, not only read: `couple` over four merged ranges of this repository
  returns the same verdict and the same checked-path count under both versions.

The re-index the pin change requires is small and worth stating exactly, because
it is the shape a future pin move will take too. Eight spec-registry shards moved
one field, `specVersion` 1.2.0 to 1.3.0, and their `shardHash` did not move at
all: the compiled content is identical and only the schema label advanced.
Fourteen codebase-index shards moved one field, `shardHash`, because
`spec-spine.toml` and the root documents are in the global-inputs hash and this
change edits both. No shard said anything different about the corpus. That
containment is a consequence of reading `.derived/` only through `spec-spine`
subcommands: a schema label a consumer never parses cannot break the consumer.

**2026-09-23: the pin moves to `=0.23.0`.** Owner-directed, as the scoped
adoption of spec-spine's published expansion line. It moves the CLI pin only.
The library dependency `spec-spine-core` moves in its own implementation
change, because `D-02` gives that crate an owning spec and this pin has none.
0.21.0 and 0.22.0 were never adopted here.

*What was adopted, by identity.* `spec-spine-cli`, `spec-spine-core` and
`spec-spine-types` 0.23.0 were published to crates.io at about 08:40Z on
2026-09-23 by the producer's owner account. Each downloaded `.crate` matches
the registry checksum:

| Crate | Checksum |
|---|---|
| `spec-spine-cli` | `6b0e7800…ca91` |
| `spec-spine-core` | `3dca8f68…e492` |
| `spec-spine-types` | `dcd35073…9dc4` |

Each records Git revision `d2bb4763`, the target of tag `v0.23.0`, in
`.cargo_vcs_info.json`, and each unpacked source equals that revision's tree
with no differing path. Between the candidate `97f82ee5` that the producer's
preparation record measured and `d2bb4763`, nothing under `crates/` changed:
the release adds only the ratification of its specs and documentation. A build
is identified by version and source revision, not by digest. The same
`cargo install --locked` gave `599d724d…f23a` under an empty `CARGO_HOME` and
`365d87ab…02c0` under `make tools`.

*The floor.*

- `DEFAULT_BYPASS_PREFIXES` is byte-identical between `v0.20.0` and `v0.23.0`:
  the same declaration, the same thirteen entries.
- `config show` differs only by the pin line and one built-in floor entry,
  `.statecraft/derived/`. From 0.23.0 the configured derived directory joins
  the floor the gate applies, not only the default `.derived/`.
- That is the one place the gate asks about fewer paths. It is compiler output
  that no spec authors, and `check` judges its freshness on every gate run.
  Spec `001` section 3.1 already forbids reading it except through the
  producer.
- The other coupling changes since 0.20.0 are narrower or stricter, not looser:
  - a deleted path is judged where it lived (its spec 100);
  - citations the renumber could not see (098);
  - a waiver's lifecycle lines, inert without them (113).
- Measured, not only read: `couple` over six merged ranges of this repository
  gives `OK` under both versions: `01df484..4d6a9d5`, `4d6a9d5..ea2076b`,
  `ea2076b..f49ac76`, `f49ac76..323ac62`, `1739131..50a5269` and
  `1739131..01df484`. (A first draft of this entry listed the fifth range
  backwards, which is an empty diff and proves nothing; it was re-measured.)

The checked-path counts differ by exactly the derived paths in each range:

| Range | 0.20.0 | 0.23.0 | Derived paths |
|---|---|---|---|
| `01df484..4d6a9d5` | 16 | 1 | 15 |
| `4d6a9d5..ea2076b` | 6 | 4 | 2 |
| `ea2076b..f49ac76` | 14 | 8 | 6 |
| `f49ac76..323ac62` | 10 | 6 | 4 |
| `1739131..50a5269` | 3 | 1 | 2 |
| `1739131..01df484` | 35 | 17 | 18 |

- One behavior is new and matters here. 0.23.0's `couple` refuses with exit 2
  when the working tree's ledger is stale, before judging. That is stricter,
  and it is why a pin move must be committed with its re-index.

*The re-index.* The move regenerates 22 shards:

- Seven spec-registry shards: registry `specVersion` 1.3.0 to 1.6.0, with each
  record gaining `sectionDigests`, spec-spine's 106.
- Fifteen codebase-index shards: `shardHash` only, because the tool version,
  `spec-spine.toml` and the root documents are global inputs.

Read through the CLI, `registry plan --json` is read schema 0.7.0 and each
ready row carries `status`, and `registry closure` resolves: for
`002-environment-lifecycle` alone it is one member, digest `419cc963…8dbd`. No
shard says anything different about the corpus's specs, and the ready set is
unchanged: `002`, `approved`.

*What this does not do.* It does not move `spec-spine-core`, invert the
producer-conformance tests, record new producer fixtures, or change any code.
It adopts no new producer capability as a runtime feature. Work scopes,
impacts, interface references and waiver lifecycles are available and not
consumed, because no requirement here calls for them.

**Consequence if rejected.** The pin returns to `=0.18.0` and `make tools`
installs that instead, since the version is read from the pin. The rows corrected
under C-16 would have to go back to naming those seven specs unreleased, which
would then be false: their release is a fact about spec-spine, not about this
pin.

**2026-09-24: the pin moves to `=0.25.0`.** Owner-directed on 2026-09-24:
qualify the published 0.25.0 carrying spec-spine's 126 to 129, after the
producer's registry-backed consumer check. It moves the CLI pin only;
`spec-spine-core` moves in its own implementation change, as in the 0.23.0
entry above. 0.24.0 was never adopted here: nothing needed a 0.24.0 capability,
and 0.24.0 carried the defect below.

*Why this release.* Measured on 2026-09-24 in a disposable clone: a spec `id`
naming a path outside the repository (`../../../../../outside/victim`) made
`compile` overwrite a file outside the repository under both 0.23.0 and
published 0.24.0, while exiting 1. 126 (a derived file stays in its
directory), 127 (a derived file is where its path says), 128 (a derived tree
stays in its repository) and 129 (a configuration passed as JSON obeys the
loader's rules) are the producer's fixes. The installed 0.25.0 refuses that
case with exit 3, and the outside file's digest is unchanged.

*What was adopted, by identity.* Tag `v0.25.0` is an annotated tag with a good
signature (ED25519, the producer owner's key), and it targets `25d46b9f`,
which is on spec-spine `main` and contains `f6afdc61` (126), `212995fe` (127),
`8446e773` (128) and `34d0d0df` (129). Its release run succeeded. The three
crates were published to crates.io at about 10:42Z on 2026-09-24 by the
producer's owner account, none yanked. Each downloaded `.crate` matches the
registry checksum:

| Crate | Checksum |
|---|---|
| `spec-spine-cli` | `1e7e7eda…8688` |
| `spec-spine-core` | `d96d89fb…3b2c` |
| `spec-spine-types` | `a941756c…5495` |

Each records Git revision `25d46b9f` in `.cargo_vcs_info.json`, with no
`dirty` flag, and each unpacked source equals that revision's
`crates/<crate>` with no differing path (the normalized `Cargo.toml` differs
as Cargo writes it; `Cargo.toml.orig` equals the tree's). `cargo install
--locked` with rustc 1.96.0 gave `35e5cc20…69dd`, and `make tools` gave
`fb29901f…8d14`; as before, a build is identified by version and source
revision, not by digest.

*The floor.* The five source files that name `DEFAULT_BYPASS_PREFIXES` are
byte-identical between `v0.23.0` and `v0.25.0`, and `config show` differs only
by the pin line.

*Coupling.* `couple` gives the same verdict and the same checked-path count
under both versions over fourteen merged ranges: the six in the 0.23.0 entry
above (1, 4, 8, 6, 1 and 17 paths, as recorded) and `6d02de4..bad7136`,
`bad7136..411234c`, `411234c..96e9f2d`, `96e9f2d..fa000c6`,
`fa000c6..fee508a`, `fee508a..2b15987`, `2b15987..fa8229d` and
`fa8229d..b2d80c9`. Four synthetic commits agree as well: a
`docs/decisions`-only change, a `src`-only change and a deleted file each
exit 1 with `C-001` naming the same owner, and a derived-only change exits 0
with no path checked. Against shards a 0.23.0 wrote, 0.25.0 refuses every
range with exit 2, "index is stale": the ledger refusal 0.23.0 already has,
and the reason this move is committed with its re-index.

*Exit codes and the text the hooks read.* `check`, `lint --fail-on-warn`,
`index check --fail-on-unresolved`, `index coverage --fail-on-untraced` and
`compile --check` give the same code under both versions on a fresh, a stale,
an invalid and a mismatched-pin tree and on an unknown verb. The report lines
the shipped hooks match (`spec-registry:` and `codebase-index:`) are
byte-identical, and the pin refusal differs only by its two version numbers,
so section 3.23 contract 2's probe still reads it.

*The re-index.* The move regenerates 22 shards, one line each:

- Seven spec-registry shards: `specVersion` 1.6.0 to 1.8.0, with every
  `shardHash` unchanged.
- Fifteen codebase-index shards: `shardHash` only.

Read through the CLI, `registry plan --json` is read schema 0.8.0 with the
same keys, the ready set is unchanged (`002`, `approved`), and every
`registry closure` digest and member count is unchanged. No shard says
anything different about the corpus.

*Evidence kinds, kept apart.* The producer's candidate testing (local archives
at `e6c5186c`) and its registry-backed consumer check (the five tests of its
0.25.0 handoff, all passing, including `statecraft-home`'s suite against the
published core in a scratch clone) are the producer's evidence. The identity,
floor, coupling, exit, hook-text and re-index measurements above are this
repository's published-package qualification of the CLI. Neither qualifies a
bundle, which is not adopted.

*What this does not do.* It does not move `spec-spine-core` or
`PRODUCER_VERSION`, change any code, or adopt a new producer capability as a
runtime feature.

**Consequence if rejected.** The pin returns to `=0.23.0`, `make tools`
installs that, and the 22 shards are regenerated back. The crafted-id defect
stays in the governing binary.

### 2026-09-25: 0.26.0

The owner decided on 2026-09-25 to adopt 0.26.0 in its own change. The CLI pin
in `spec-spine.toml` and the linked `spec-spine-core` in the root `Cargo.toml`
move together, as one producer identity.

*Identity.* Tag `v0.26.0` is annotated and signed. `git tag -v` reports a good
ED25519 signature from the producer owner's key. The tag targets
`8f2a8f75000af8f8c7348d87928891306b8d65a6`, which is contained in the
producer's `origin/main`, and the release workflow run for the tag succeeded.

| Crate | Registry checksum (= downloaded `.crate`, = `Cargo.lock`) |
|---|---|
| `spec-spine-cli` | `fd3a9901…ba5c` |
| `spec-spine-core` | `d98103ff…ae0a` |
| `spec-spine-types` | `89c4f7e9…29aa` |

Each crate records `8f2a8f75` in `.cargo_vcs_info.json`, with no `dirty` flag,
and each unpacked source equals `git archive v0.26.0`'s `crates/<crate>`, with
`Cargo.toml.orig` equal to the tree's. Those two were measured on the morning
of 2026-09-25 when the release was published. The signature, the checksums in
`Cargo.lock` and the install digest were re-checked for this entry.
`cargo install --locked` with rustc 1.96.0 gave `4d2742f7…` in both
installs. As before, a build is identified by
version and source revision, not by digest.

*The floor.* No `DEFAULT_BYPASS_PREFIXES` line changed between `v0.25.0` and
`v0.26.0`. Four of the five files that name it changed for other reasons. In
spec-spine's 132, a pin not met becomes `Error::Refused`. In `couple.rs`, a
doc comment changed and nested `if let` became a let chain with the same
logic. `config show` differs only by the pin line.

*Coupling.* `couple` gives the same exit code, the same checked-path count and
the same text (apart from the version) under both versions over eleven merged
ranges on the first-parent history: `cfe6b70..c248f16`, `c248f16..bcba1f4`,
`bcba1f4..38d30b9`, `38d30b9..29005a3`, `29005a3..3f4826b`, `3f4826b..dc62abc`,
`dc62abc..bde4991`, `bde4991..d5633d6`, `d5633d6..cf7d9d6`, `cf7d9d6..e61b191`
and `e61b191..9bb6188` (10, 8, 8, 22, 3, 12, 18, 3, 36, 8 and 1 paths). Each
was run in its own clone, with shards written by that version.

Three synthetic commits agree as well. A re-indexed `docs/decisions` change
exits 1 under both, with byte-identical `C-001` output naming spec `001`. A
`src` change and a deleted file each exit 1 with `C-001`. An unindexed
`docs/decisions` change, and a hand-edited shard, each refuse as "index is
stale", which is 2 under 0.25.0 and 1 under 0.26.0. That is spec-spine's 132
and the only difference.

*Exit codes and the text the hooks read.* This is the one break (spec-spine's
132): stale moves from 2 to 1, a pin not met from 3 to 2, and 4 is new for a
failed read. An invalid corpus stays 1 and an unknown verb stays 3. Measured
on `check`, `lint --fail-on-warn`, `index check --fail-on-unresolved`,
`index coverage --fail-on-untraced`, `compile --check`, `registry closure` and
`config show`, on a fresh, a stale, an invalid, an unresolved and a
mismatched-pin tree. The report lines the shipped hooks match are
byte-identical under both versions: `spec-registry:` and `codebase-index:`
(fresh, `STALE`, `INVALID`, and `fresh, but REFUSED` for an unresolved
claim). The pin refusal still says "requires spec-spine"; 0.26.0 prefixes it
with `refused:` where 0.25.0 said `config error:`. The `--json` envelope is
1.0.0: `ok` is gone and `outcome` carries the verdict.

Every reader in this repository was changed to read both tables before this
move. The Rust readers changed in #156 (spec `002`, `003`, `004` and `005`
section 5). The delivered hooks changed in #157 (spec `002` section 5), as an
authority change of its own. The rendered `gate.sh` already chose its table
by the pinned release (#155).

*The re-index.* The move regenerates 15 shards, one line each: the
codebase-index `shardHash` only. No spec-registry shard changes (`specVersion`
stays 1.8.0). Read through the CLI, `registry plan --json` is read schema
0.8.0 with the same keys. The ready set is unchanged (`002`, `approved`), and
every `registry closure` digest and member count is unchanged for all seven
specs.

*The declared toolchain floor.* `spec-spine-core` and `spec-spine-types`
0.26.0 declare `rust-version = "1.90"`. The workspace floor moves from 1.88 to
1.90: `cargo +1.90.0 build --workspace --locked` succeeds, and 1.89.0 is
refused by Cargo naming those two crates.

*Evidence kinds, kept apart.* The producer's evidence is its release record
and its handoff (`statecraft-handoff-0.26.0.md`, which lists the consumer tests
it ran). This repository's published-package qualification of the CLI and the
library is the identity, floor, coupling, exit, hook-text, re-index and
toolchain measurements above. Neither qualifies a bundle, which is not
adopted.

*What this does not do.* It changes no runtime behavior. The readers that
depend on the exit table already read both. It does not adopt #118's family
exit contract for statecraft's own verbs, the exact-pin scaffold (spec-spine's
131), or planned claims (063, bounded by 130) as features. Each is its own
change.

**Consequence if rejected.** Both pins return to `=0.25.0`, the floor returns to
1.88, `make tools` installs 0.25.0, and the 15 shards are regenerated back.
The readers from #156 and #157 stay, because they read both tables.

### 2026-09-25: 0.27.0

The owner decided on 2026-09-25 to adopt 0.27.0 in its own change, after the
readers and the hooks that read it. The CLI pin in `spec-spine.toml` and the
linked `spec-spine-core` in the root `Cargo.toml` move together, as one
producer identity. The producer's handoff is
`statecraft-handoff-0.27.0.md` (evidence commit `2b71c97`).

*Identity.* Tag `v0.27.0` is annotated and signed. `git tag -v` reports a good
ED25519 signature from the producer owner's key (`SHA256:h51+SsiQ…jEg`). The
tag targets `d78fb09a3cde1e7862c901ce731f29dd5d6073a0`, which is contained in
the producer's `origin/main`.

| Crate | Registry checksum (= downloaded `.crate`, = `Cargo.lock`, = handoff) |
|---|---|
| `spec-spine-cli` | `2ad9d110…8ded2` |
| `spec-spine-core` | `04c0165e…d9b5` |
| `spec-spine-types` | `e42b6c94…610e` |

Each crate from the crates.io index records `d78fb09a` in
`.cargo_vcs_info.json`, with no `dirty` flag, and each unpacked source equals
`git archive v0.27.0`'s `crates/<crate>`, with `Cargo.toml.orig` equal to the
tree's. (This host's Cargo home also holds 0.27.0 extractions from local
registries naming other revisions, left by the producer's pre-release
rehearsals; this build resolves the crates.io index only, which `Cargo.lock`
records.) `cargo install --locked` with rustc 1.96.0 gave `f92ff556…`.

*The floor.* The `DEFAULT_BYPASS_PREFIXES` definition is byte-identical at
`v0.26.0` and `v0.27.0`. Of the files that name it, four changed for other
reasons: `couple.rs` replaces its freshness check with the guard of
spec-spine's 145, `lib.rs` exports the new items, `config.rs` validates
`specs_dir` and `standards_dir` as paths inside the repository (144), and
spec-spine's own `spec-spine.toml` moves its pin.

*Coupling.* `couple` gives the same exit code, the same checked-path count and
the same text (apart from the version) under 0.26.0 and 0.27.0 over the
eleven merged ranges of the 0.26.0 entry. Each was run in its own clone with
shards written by that version, in a commit that also unpins
`spec-spine.toml`, so every count is one higher than the 0.26.0 entry's (11,
9, 9, 23, 4, 13, 19, 4, 37, 9 and 2 paths).

Seven synthetic commits, each against a clone of `main`:

- A re-indexed `docs/decisions` change, a `src` change and a deleted file each
  exit 1 with `C-001` under both. The one text difference is the `C-001`
  footer, which gains "An `amends` edge does not do this: it changes what the
  amended spec requires, never who owns its code (spec 142)."
- A hand-edited shard is stale, exit 1, byte-identical.
- An unindexed `docs/decisions` change is stale, exit 1, under both. 0.26.0
  names 15 stale shards; 0.27.0 names one, `inputs.json` (spec-spine's 141).
- An unresolved claim at `implementation: complete` is exit 1 under both. It
  is "index is stale" under 0.26.0 and "validation failed" with the `I-004`
  claim under 0.27.0 (145).
- A link leaving the repository couples clean under 0.26.0 (exit 0). 0.27.0
  refuses to read the repository, exit 2 (144).

*Exit codes and the text the hooks read.* The exit table is 0.26.0's. On
`check` and `check --fail-on-unresolved`, over a fresh, a stale, an invalid,
an unresolved (at `complete`, and at `in-progress` under the flag) and a
mismatched-pin tree, the exit codes and every line the shipped hooks match
(`spec-registry:`, `codebase-index:`, the pin refusal) are byte-identical
under both versions apart from the version string. What 0.27.0 adds and the
readers had to meet was measured on the same day:

- a link leaving the repository is `refused:`, exit 2, at every reading verb;
- `specs_dir = "C:specs"` and `derived_dir = "out/nul"` are `config error:`,
  exit 2, where 0.26.0 failed later with exit 4;
- the guarded readers call an unresolved claim `validation failed`, exit 1;
- `check --json` still reports the index half of an unresolved claim as
  `"fresh": false` (spec-spine plans to change that in 0.28.0), and nothing
  in this product reads `check --json`;
- the delta report is schema 0.2.0, with a `relocation` class and a
  `relocations` list.

Invalid configuration already said `config error:` at exit 2 under 0.26.0,
which the readers from #156 and #157 read as stale. #159 (the Rust readers,
specs `002`, `003` and `005` section 5) and #161 (the delivered hooks, spec
`002` section 5) fixed that and met the rest before this move.

*The re-index.* The move regenerates 22 shards and writes one new file. The
15 codebase-index shards each change `schemaVersion` (1.1.0 to 1.2.0) and
`shardHash`, and the 7 spec-registry shards each change `specVersion` (1.8.0
to 1.9.0). The new file is `.statecraft/derived/codebase-index/inputs.json`,
the inputs record of spec-spine's 141, which a later governance edit rewrites
alone. Measured on a clone after the move: one `README.md` line and one
`index` changed `inputs.json` and nothing else. Read through the CLI,
`registry plan --json` has the same keys, the ready set is unchanged (`002`),
and every `registry closure` digest and member count is unchanged for all
seven specs. The `[index]` comment in `spec-spine.toml` now mirrors 0.27.0's
scaffold: "Extra files recorded in the index's inputs record
(codebase-index/inputs.json), so a change to one rewrites that file."
`AGENTS.md`'s refresh paragraph says the same.

*The library.* This product links `spec-spine-core` for `scaffold_init_json`
only. `DeltaClass::Relocation`, the five new public fields and the `Verdict`
change reach no match or struct literal here: the workspace builds and every
test passes against 0.27.0 unchanged, before this change's own additions. The
declared toolchain floor stays 1.90, which `spec-spine-core` and
`spec-spine-types` 0.27.0 declare: `cargo +1.90.0 build --workspace --locked`
succeeds.

*No impact, stated.* 136 to 140 and 146 are the producer's own acceptance
coverage and change no behavior this product reads. 143 (a CRLF checkout of
the derived tree reads fresh) needs nothing here: this repository has no
`.gitattributes` workaround to remove and no Windows CI job. 142's `L-017` and
`L-018` do not fire on this corpus: `lint --fail-on-warn` under 0.27.0 reports
0 warnings. 130 and 131 were adopted with 0.26.0's table and are unchanged.

*Evidence kinds, kept apart.* The producer's evidence is its release record
and its handoff, which lists the consumer tests it ran. This repository's
qualification of the CLI and the library is the identity, floor, coupling,
exit, hook-text, re-index and toolchain measurements above, plus
`the_real_spec_spine_refuses_a_link_leaving_the_repository` against the pinned
binary. Neither qualifies a bundle, which is not adopted.

*What this does not do.* It changes no runtime behavior beyond the readers
already merged. It does not adopt #118's family exit contract for
statecraft's own verbs, `relocates` or partial `supersedes` for the `002`
split (Part 2 of spec `001`'s amendment-model entry, still held), or a
placement of the `relocation` class in spec `005` section 3.3.2. Each is its
own change.

**Consequence if rejected.** Both pins return to `=0.26.0`, `make tools`
installs 0.26.0, the 22 shards are regenerated back, and `inputs.json` is
removed. The readers from #159 and #161 stay, because they read both
releases.

### 2026-09-29: 0.28.0

The owner decided on 2026-09-29 to adopt 0.28.0 as the next change, the
recommended default after spec `007` section 3.4 left the `check` translation
to this release. The CLI pin in `spec-spine.toml` and the linked
`spec-spine-core` in the root `Cargo.toml` move together, as one producer
identity. The producer's handoff is `statecraft-handoff-0.28.0.md`, released
2026-09-26.

*Identity.* Tag `v0.28.0` is annotated and signed. `git tag -v` reports a good
ED25519 signature from the producer owner's key (`SHA256:h51+SsiQ…jEg`). The
tag targets `854e5deaf968f4cfed95f2aed7275aa77c6b0398`, which is contained in
the producer's `origin/main`.

| Crate | Registry checksum (= downloaded `.crate`, = `Cargo.lock`, = handoff) |
|---|---|
| `spec-spine-cli` | `9556fc4f…6156b` |
| `spec-spine-core` | `61f497d1…96a9` |
| `spec-spine-types` | `da2fa877…c001f` |

Each crate records `854e5dea` in `.cargo_vcs_info.json`, with no `dirty`
flag, and each unpacked source equals `git archive v0.28.0`'s
`crates/<crate>`, with `Cargo.toml.orig` equal to the tree's. `cargo install
--locked` with rustc 1.96.0 gave `1324df82…5a08`.

*The floor.* The `DEFAULT_BYPASS_PREFIXES` definition is byte-identical at
`v0.27.0` and `v0.28.0`. Of the files that name it, one changed for another
reason: `lib.rs` builds the `check --json` index report from the freshness
report (spec-spine's 152).

*Coupling.* `couple` gives the same exit code, the same checked-path count and
the same text (apart from the version) under 0.27.0 and 0.28.0 over the
twelve most recent merged ranges, `#149` to `#178` (3, 3, 5, 8, 32, 25, 11,
14, 23, 3, 2 and 4 paths, oldest first). Each was run in its own clone with
shards written by that version, in a commit that also unpins
`spec-spine.toml`.

*Exit codes and the text the hooks read.* On `check` and `check
--fail-on-unresolved`, over a fresh, a stale, a hand-edited, an invalid, an
unresolved (at `complete`), a mismatched-pin and an invalid-configuration
tree, the exit codes and the whole output are byte-identical under both
versions apart from the version string. Nothing in this product reads `check
--json`, whose index half is the one `check` answer 0.28.0 changes.

*What 0.28.0 changes that a reader here had to meet.* Every `--json` read now
answers a failure with the family envelope on stdout and nothing on stderr
(152 section 3.2). `registry closure --request - --json`, which spec `003`
section 3.1.3 reads, was measured on a clone of this repository under both
versions: a stale ledger (exit 1), a pin not met (exit 2) and a spec that does
not resolve (exit 1) keep their exit codes and their words, which move from
stderr to `error.message`. The reader decided by the stderr words alone, so
under 0.28.0 it read the stale ledger as an unresolved member and the pin
refusal as stale; the tests passed because they feed the reader 0.27.0's
bytes. This change reads the envelope's message when stderr is empty (spec
`003` section 5, 2026-09-29), with a test recorded from 0.28.0's answers. The
other `--json` reads were checked: `registry list` and `registry plan` run
only after `check` passed and a failure there already fails to parse; the
hook's `config show --json` read discards a failure either way; `verify
--json` and `verify --plan --json` are not among the seventeen reads 152
changed.

*The re-index.* The pin move rewrites one file,
`.statecraft/derived/codebase-index/inputs.json`, whose `spec-spine.toml`
content hash changes; no registry or index shard changes, because the registry
(1.9.0) and index (1.2.0) schemas are unchanged. `registry plan --json` has
the same keys and `lint --fail-on-warn` reports 0 warnings. Spec `003`'s
decision entry then rewrites that spec's shards, as any edit does. The
re-rendered environment moves only the two pins in
`.statecraft/environment.json`; every rendered file is unchanged.

*The library.* This product links `spec-spine-core` for `scaffold_init_json`
only. `IndexCheckReport`'s new `unresolved_claims` field reaches no struct
literal here. The declared toolchain floor stays 1.90, which
`spec-spine-core` and `spec-spine-types` 0.28.0 declare: `cargo +1.90.0 build
--workspace --locked` succeeds.

*No impact, stated.* 147 refuses a `.statecraft` linked outside the
repository; this repository's `.statecraft` is a directory and the product
creates none as a link. 152 section 3.3 changes one `compact` message this
product does not read. 148 to 151 and 154 are the producer's own tests,
installer and sweep. Verdict schema `1.1.0` is MINOR and no reader here
refuses it.

*Evidence kinds, kept apart.* The producer's evidence is its release record
and handoff. This repository's qualification is the identity, floor,
coupling, exit, hook-text, closure, re-index and toolchain measurements above,
plus `make gate` and `make code` against the pinned binary. Neither qualifies
a bundle, which is not adopted.

*What this does not do.* It does not replace 002 section 3.23's `check`
translation, which still reads `check`'s human answer, unchanged in 0.28.0;
reading the envelope instead is its own amendment of `002`, which spec `007`
section 3.4 left to this release and which needs the owner's ratification.

**Consequence if rejected.** Both pins return to `=0.27.0`, `make tools`
installs 0.27.0, `inputs.json` and the environment pins are regenerated back.
The closure reader stays, because it reads both releases.


### 2026-10-10: 0.29.0 candidate for Wire Witness

The owner requested the newest Statecraft CLI and spec-spine dependencies for
Wire Witness on 2026-10-10. Statecraft main
`4c12c5236b8e507f0c7569274862a4f5579d101d` still linked 0.28.0, so its
supported consumer migration refused 0.29.0. This isolated prerequisite moves
the exact CLI and linked-core pins together. It changes no source API, acceptance instruction, or approved spec.
Supported self-initialization also renders current profile revision 16, adding
its remote desired-state document and preserving the recorded parameters.
Generated scripts differ only in their rendered-profile headers; remote
settings are not applied. This is a local adoption
candidate, not a merged producer or a published Statecraft release.

Tag `v0.29.0` targets `519e9d59b842a6695978b7929158e59a40374ce4`.
Its ED25519 signature verifies with the owner's existing Git signing key;
the target matches the remote tag. The registry lock records both exact
0.29.0 crates and their registry checksums. `DEFAULT_BYPASS_PREFIXES` and
`scaffold_init_json` are unchanged between release tags. The release adds
selected-content, affected-acceptance and consumer-contract commands and
manifest projections. Existing consumers are checked rather than being
silently switched to those optional capabilities.

The consumer must use the build from this exact candidate for plan and apply.
A local successful migration does not imply upstream merge, owner environment
approval, publication, or machine qualification. Evidence is kept under
`.statecraft/state/spine-029/` in this task worktree.

Rejection restores both pins and the lockfile together, then regenerates the
environment declaration and derived artifacts with the restored producer.

### 2026-10-21: 0.31.0

The owner approved adopting 0.31.0 under `D-06` on 2026-10-20. The CLI pin in
`spec-spine.toml` and the linked `spec-spine-core` in the root `Cargo.toml`
move together as one producer identity. The pin was moved through spec `033`'s
consented route, not by hand: `init plan . --spine '=0.31.0'` with this
change's build reported one authored value edit (bytes 1282 to 1289 of
`spec-spine.toml`) and every managed file unchanged, under plan identity
`spine-init:da0ab034…b51`, and `init apply` with that identity wrote it and
recorded it in `.statecraft/environment.json`'s `spinePin`. 0.30.0 was never
adopted here.

*Identity.* Tag `v0.31.0` is annotated and signed; `git tag -v` reports a good
ED25519 signature from the producer owner's key (`SHA256:h51+SsiQ…jEg`). It
targets `bcd91b8f223e865fd14d51c1f836bf87c610ce68`, contained in the
producer's `origin/main`, and the remote tag peels to the same commit.

| Crate | Registry checksum (= downloaded `.crate`, = index, = `Cargo.lock`) |
|---|---|
| `spec-spine-cli` | `4ab4bff5…ae6e` (not in `Cargo.lock`; installed only) |
| `spec-spine-core` | `de002551…15e2` |
| `spec-spine-types` | `c67df467…9a1f` |

Each crate records `bcd91b8f` in `.cargo_vcs_info.json` with no `dirty` flag,
and each unpacked source equals `git archive v0.31.0`'s `crates/<crate>`, with
`Cargo.toml.orig` equal to the tree's. `cargo install --locked` with rustc
1.96.0, and `make tools` from the new pin, both gave `fdd1c1f9…7e0c`.

*The floor.* The `DEFAULT_BYPASS_PREFIXES` definition is byte-identical at
`v0.29.0`, `v0.30.0` and `v0.31.0`, and `couple.rs` and `cmd_config.rs`, the
two files that name it, are unchanged between `v0.29.0` and `v0.31.0`.

*Coupling.* `couple` gives the same exit code, the same checked-path count and
the same text (apart from the version) under 0.29.0 and 0.31.0 over the twelve
most recent merged ranges, `#273` to `#284` (5, 6, 7, 7, 5, 9, 10, 7, 4, 7, 11
and 3 paths, in merge order). Each version ran in its own clone at `bcde936`
with shards written by that version, in a commit that also unpins
`spec-spine.toml`.

*Exit codes and the text the hooks read.* On `check` and `check
--fail-on-unresolved`, over a fresh, a stale, a hand-edited, an invalid (a
malformed YAML flow sequence and an unknown status), an unresolved, a
mismatched-pin and an invalid-configuration tree, the exit codes and the whole
output are byte-identical under both versions apart from the version string.
One text does change: `compile` on malformed frontmatter keeps code `V-002`
and exit 1, but the parser's message under it is the new reader's, with a
source excerpt on the following lines. Nothing in this product or its rendered
scripts reads that message.

*What 0.31.0 changes that a reader here had to meet.* Spine spec 196 moves
YAML parsing off `serde_yaml` and `unsafe-libyaml` to `serde-saphyr` over
`granit-parser`; every one of this corpus's 43 frontmatters compiles to the
same registry content, which the re-index below shows. The registry schema
moves to 1.10.0 and the index schema to 1.3.0 (spine 163); no reader here
names either version, and the delta report (0.2.0) and verdict (1.1.0) schemas
this product reads are unchanged. The release adds, as optional capabilities
no reader here uses yet: incremental context packets, `context delta` and
`context apply` (164), over the repository-scoped context packet (159);
documentation manifests and their freshness (160); the selected-content
accessor answering every resolver outcome (155, 163); the capability catalog
(162), edit plans (165), reference pages (166) and the read-only tool
projection (167). Spine numbers here are the producer's current ones; its old
156 and 157 now name its profile-10 adoption and its merge-queue sweep, so
spec `019`'s citations of 155, 156 and 157 are re-read when 019 is built
against this release.

*The re-index.* Every shard restamps its schema and changes in nothing else:
53 codebase-index files move `schemaVersion` from 1.2.0 to 1.3.0, 43 registry
files move `specVersion` from 1.9.0 to 1.10.0, and `inputs.json` changes two
content hashes, `spec-spine.toml`'s and this file's. All 97 regenerated files
are committed in this change. The AI review policy excludes
`.statecraft/derived` from its authored-diff input, so their absence from
that filtered list is not evidence of absence from the head; the exact-head
governance gate establishes their presence and freshness. `make gate` passes
under the new pin. The
environment record moves its two pins and the `spinePin` record; every
rendered file is unchanged.

*The library.* This product links `spec-spine-core` for
`scaffold_init_opts_json` only; between the tags `lib.rs` only gains
exports, and the scaffold source is unchanged. The lockfile adds the new YAML
reader and its dependencies. The declared toolchain floor stays 1.90, which
0.31.0 declares: `cargo +1.90.0 build --workspace --locked` succeeds.

*Evidence kinds, kept apart.* The producer's evidence is its signed tag and
its release spec, spine 199. This repository's qualification is the identity,
floor, coupling, exit, hook-text, re-index and toolchain measurements above,
plus `make gate` against the pinned binary, the targeted tests of the pin
route and the linked producer, and CI's `code` job for the whole workspace.

*What this does not do.* It does not remove `unsafe-libyaml` from this
workspace: `statecraft-home` depends on `serde_yaml` directly, to read
workflow YAML, so the advisory spine 196 answers still applies here, and its
removal is a separate dependency change. It adopts none of the new
capabilities above; a consumer of packet deltas is spec `019`'s to specify.

**Consequence if rejected.** Both pins return to `=0.29.0` through the same
consented route (`init plan . --spine '=0.29.0'` with a build linking 0.29.0),
`make tools` installs 0.29.0, the lockfile is restored, and the shards are
regenerated by 0.29.0, which restamps them back.

### 2026-10-30: 0.32.0

The owner asked for this adoption on 2026-10-30 ("bump statecraft-cli to
spec-spine-core 0.32"). The CLI pin in `spec-spine.toml` and the linked
`spec-spine-core` in the root `Cargo.toml` move together as one producer
identity. The pin moved through spec `033`'s consented route: `init plan .
--spine '=0.32.0'` with this change's build reported one authored value edit (bytes 1282 to 1289 of
`spec-spine.toml`) and every managed file unchanged, under plan identity
`spine-init:5f07cd6c…51e4`, and `init apply` with that identity wrote it and recorded
it in `.statecraft/environment.json`'s `spinePin`. This repository's own
setup profile moved to revision 21 first, in its own pull request (#356). The
plan then re-rendered no managed file, and the adoption stays one producer
move (`D-06`).

*Identity.* Tag `v0.32.0` is annotated and signed. `git tag -v` reports a good
ED25519 signature from the producer owner's key (`SHA256:h51+SsiQ…jEg`). It
targets `7d649eb2c6876d3fad01512dccf5f11fa12db5cf`, contained in the
producer's `origin/main`, and the remote tag peels to the same commit.

| Crate | Registry checksum (= downloaded `.crate`, = index, = `Cargo.lock`) |
|---|---|
| `spec-spine-cli` | `e6a694c4…2f2` (not in `Cargo.lock`; installed only) |
| `spec-spine-core` | `973e77cf…7e0` |
| `spec-spine-types` | `e8944573…e3c` |

Each crate records `7d649eb2` in `.cargo_vcs_info.json` with no `dirty` flag.
Each unpacked source equals `git archive v0.32.0`'s `crates/<crate>`, and its
`Cargo.toml.orig` equals the tree's. `cargo install --locked` with rustc
1.96.0, and `make tools` from the new pin, both gave `9ea455b3…c1cf`.

*The floor.* `couple.rs`, which defines `DEFAULT_BYPASS_PREFIXES`, and
`cmd_config.rs`, the other file that names it, are byte-identical between
`v0.31.0` and `v0.32.0`.

*Coupling.* `couple` gives the same exit code and the same text (apart from
the version) under 0.31.0 and 0.32.0 over the twelve most recent merged
ranges, `#344` to `#355`. Each version ran in its own clone at `55d76127`,
with shards written by that version, in a commit that also unpins
`spec-spine.toml`.

*Exit codes.* Eight trees, each checked with `check` and with `check
--fail-on-unresolved`:

- a fresh tree;
- a stale one;
- a hand-edited shard;
- a malformed YAML flow sequence;
- an unknown status;
- an unresolved claim;
- a mismatched pin;
- an invalid configuration.

On each, the exit code and the whole output are byte-identical under both
versions, apart from the version string.

*What 0.32.0 changes that a reader here had to meet.*

- **Registry schema 1.11.0 (spine 207).** It adds `declaresAcceptance` to a
  record whose own `## Verification` section holds a command; the field is
  omitted when false. No reader here names a registry schema version or the
  field.
- **`serde-saphyr` 2.0.0 and `granit-parser` 2.0.0 (spine 205).** The YAML
  reader moves to these, with the same refusal of a non-finite float. Every
  frontmatter in this corpus compiles to the same content apart from the new
  field, which the re-index below shows.
- **Optional capabilities, adopted by none of this product's readers.**
  - `resolve-derived` (spine 206): regenerates the derived tree after a
    stopped rebase or merge. It generalizes this repository's
    `scripts/resolve-shard-conflicts.sh`, which stays.
  - `registry list --implementation` and `--has-acceptance` (spine 207).

*The re-index.* All 66 registry shards move `specVersion` from 1.10.0 to
1.11.0, and 52 of them gain `declaresAcceptance: true`. They change in
nothing else. The codebase index keeps schema 1.3.0, and its `inputs.json`
changes two content hashes: `spec-spine.toml`'s and this file's. Every
regenerated file is committed in this change. The AI review policy leaves
`.statecraft/derived` out of its authored-diff input, so their absence from
that filtered list is not evidence of absence from the head. The exact-head
governance gate establishes their presence and freshness. `make gate` passes
under the new pin. The environment record moves its two pins and the
`spinePin` record, and every rendered file is unchanged.

*The library.* This product links `spec-spine-core` for the scaffold
(`scaffold_init_json`, `scaffold_init_opts_json`) and the context packet
(`context_packet_document`, `packet_digest`). Between the tags their sources
are unchanged, and `lib.rs` only gains `resolve_derived` and a defaulted list
filter. The lockfile moves the three spine crates, plus `serde-saphyr` and
`granit-parser` to 2.0.0. The declared toolchain floor stays 1.90, which
0.32.0 declares, and `cargo +1.90.0 build --workspace --locked` succeeds.

*Evidence kinds, kept apart.*

- **The producer's evidence:** its signed tag and its release spec, spine 208.
- **This repository's qualification:**
  - the identity, floor, coupling, exit, re-index and toolchain measurements
    above;
  - `make gate` against the pinned binary;
  - the targeted tests of the pin route and the linked producer;
  - CI's `code` job for the whole workspace.

*Two test changes beside the adoption.* Two tests compared the live engine
with the literal version 0.31.0: an assertion in
`crates/statecraft-home/tests/context_producer.rs`, and the stub engine's
`--version` answer in `crates/statecraft-cli/tests/context_run.rs`. Each now
reads the adopted pin from `spec-spine.toml`, so a later adoption does not
edit them. They are the only paths outside the adoption's own files. They
couple to owning specs, and the owner approved a `Spec-Drift-Waiver` for
them on this pull request on 2026-10-30, rather than an edit to an approved
spec. No product code changes.

*What this does not do.* It adopts none of the capabilities above. It does
not remove `unsafe-libyaml`, which `statecraft-home`'s direct `serde_yaml`
dependency keeps.

**Consequence if rejected.** Both pins return to `=0.31.0` through the same
consented route: `init plan . --spine '=0.31.0'` with a build linking 0.31.0.
`make tools` then installs 0.31.0, the lockfile is restored, and 0.31.0
regenerates the shards, restamping them back.

### 2026-12-25: 0.33.0

The owner chose this adoption on 2026-12-25 ("spec-spine upgrade: A"): a
release of this product built with 0.33.0, so that a repository pinned to
0.33.0 can be upgraded with it. `env upgrade` refuses when a repository's exact
pin differs from the linked `spec-spine-core`. The CLI pin and the linked core
move together as one producer identity. The pin moved through spec `033`'s
consented route: `init plan . --spine '=0.33.0'` with this change's build
reported one authored value edit (bytes 1282 to 1289 of `spec-spine.toml`) and
every rendered file unchanged, under plan identity `spine-init:805edf69…6937`.
`init apply` with that identity wrote it and recorded it in
`.statecraft/environment.json`'s `spinePin`. This repository's own setup
profile moved to revision 49 first (#943).

*Identity.* Tag `v0.33.0` is annotated and signed. `git tag -v` reports a good
ED25519 signature from the producer owner's key (`SHA256:h51+SsiQ…jEg`). It
targets `4b73d4e4f770f6ca1e767cf750872507785a0c27`, contained in the producer's
`origin/main`.

| Crate | Registry checksum (= downloaded `.crate`, = index, = `Cargo.lock`) |
|---|---|
| `spec-spine-cli` | `6736acbc…d046` (not in `Cargo.lock`; installed only) |
| `spec-spine-core` | `78581fe7…1821` |
| `spec-spine-types` | `83c54cf0…b323` |

Each crate records `4b73d4e4` in `.cargo_vcs_info.json` with no `dirty` flag.
Each unpacked source equals `git archive v0.33.0`'s `crates/<crate>`, and its
`Cargo.toml.orig` equals the tree's. The binary used here is the one from the
producer's attested release for macOS on arm64, `5fcb2df6…9eb`.

*The floor.* `couple.rs`, which defines `DEFAULT_BYPASS_PREFIXES`, and
`cmd_config.rs`, the other file that names it, are byte-identical between
`v0.32.0` and `v0.33.0`.

*Coupling.* `couple` gives the same exit code and the same text (apart from the
version) under 0.32.0 and 0.33.0 over the twelve most recent merged ranges
ending at `24e859d1`. Each version ran in its own clone, with shards written by
that version, in a commit that also unpins `spec-spine.toml`.

*What coupling waives by itself grows, and nothing here is affected.*
(Corrected 2026-12-25, after the release of statecraft-cli 0.3.1: this paragraph
first left out the setting that turns the rule on.) Since 0.33.0 (spine 214) a diff made only of version
moves in `rust-toolchain.toml`'s channel, `spec-spine.toml`'s `required_version`
and the versions of existing cargo-vet exemptions passes as dependency-only, as
`Cargo.toml` versions already did. That happens only where `spec-spine.toml` sets
`auto_waive_dependency_only = true`. This repository sets it to `false`, so
neither the old rule nor the wider one acts here.

Where it is `true`, the rule acts inside `couple`, before any waiver in a pull
request is read, so a profile's rule that a wider waiver needs the owner does not
see it. A repository whose specs own one of those files then loses the prompt for
a spec edit. The owner decided this on 2026-12-25 ("214: accept and tighten"):
such a repository may adopt 0.33.0 with the rule as it is, and a later spec-spine
release is to narrow it to a version that moves forward (spine 239, a draft today).

*Exit codes.* The eight trees of the 0.32.0 entry, each checked with `check`
and with `check --fail-on-unresolved`, give byte-identical output and the same
exit codes under both versions, apart from the version string.

*What 0.33.0 changes that a reader here had to meet.*

- **Delta schema 0.3.0 (spine 219).** It adds the class `fulfilled`. This
  product has read that line since spec `162`.
- **The YAML reader** moves to `serde-saphyr` 3.1.0 and `granit-parser` 3.1.1,
  and a radix prefix is only lowercase (spine 222), so `0XFF` stays a string.
  All 194 specs compile to the same registry.
- **A new lint note, `L-020` (spine 235),** for front matter that is not in the
  plain form. It is off as an error by default.
- **The scaffold** writes that lint key in a new configuration, and puts the
  lifecycle comments of a new spec on their own lines. A repository that
  `init` creates from now on gets both; an adopted one is never rewritten.
- **`couple` says how many uncommitted paths it did not judge** (spine 228), on
  standard error and without changing the verdict.

*The re-index.* No registry shard changes. The codebase index changes the
content hashes in its `inputs.json` and nothing else.

*The library.* This product links `spec-spine-core` for the scaffold, the
context packet, the capability catalog and the YAML reader. The lockfile moves
the two spine crates and the two parser crates named above, drops
`arraydeque`, and re-resolves which existing versions two platform crates use.
The declared toolchain floor stays 1.90, which 0.33.0 declares.

*What this does not do.* It adopts none of 0.33.0's optional capabilities, and
no product code or test changes.

**Consequence if rejected.** Both pins return to `=0.32.0` through the same
consented route with a build linking 0.32.0, the lockfile is restored, and
0.32.0 regenerates the index.

### 2026-12-26: 0.34.0

The next release of this product is built with 0.34.0, so that it can upgrade a
repository pinned to 0.34.0. `env upgrade` withholds the setup profile when a
repository's exact pin differs from the linked `spec-spine-core`, and release
0.4.0 links 0.33.0. The CLI pin and the linked core move together as one producer
identity. The owner decides this adoption by signing its pull request.

The pin moved through spec `033`'s consented route: `init plan . --spine
'=0.34.0'` reported one authored value edit (bytes 1282 to 1289 of
`spec-spine.toml`) and every rendered file unchanged, under plan identity
`spine-init:e768de66…ea69`, and `init apply` with that identity wrote it and
recorded it in `.statecraft/environment.json`'s `spinePin`. The binary for that
step was v0.3.1's source with its linked core moved to 0.34.0, because this
repository recorded setup profile revision 49 on that day and this change's own
build renders only revision 51. The repository has recorded revision 51 since;
the pin edit is the same.

*Identity.* Tag `v0.34.0` is annotated and signed. `git tag -v` reports a good
ED25519 signature from the producer owner's key (`SHA256:h51+SsiQ…jEg`). It
targets `653c4735c2e1eef7f92f02986894723a0bae79c1`.

| Crate | Registry checksum (= downloaded `.crate`, = index, = `Cargo.lock`) |
|---|---|
| `spec-spine-cli` | `275cdf31…052e` (not in `Cargo.lock`; installed only) |
| `spec-spine-core` | `50ca3d2a…9a74` |
| `spec-spine-types` | `a773ba1d…fc94` |

Each crate records `653c4735` in `.cargo_vcs_info.json` with no `dirty` flag.
Each unpacked source equals `git archive v0.34.0`'s `crates/<crate>`, and its
`Cargo.toml.orig` equals the tree's. The binary used here is the one from the
producer's attested release for macOS on arm64, `d7e74b6f…9a70`.

*The floor.* `DEFAULT_BYPASS_PREFIXES` and `cmd_config.rs`, the other file that
names it, are unchanged since `v0.33.0`. `couple.rs`, which defines it, changes
in how it finds a path's owners, measured next.

*Coupling.* `couple` gives the same exit code, 0, under 0.33.0 and 0.34.0 over
the twelve most recent merged ranges ending at `11ecabbe`. Each version ran in
its own clone, with shards written by that version. Repeated over the fourteen
most recent merged changes ending at `1c229459`, the exit codes are again equal.

*A claim on part of a file owns that part (spine 246).* Before, a spec that
claims a section or a symbol also counted as an owner of the whole file. Now it
owns a change only where the change meets its claim, or where no other spec owns
the change. With one line added to every source, script and document file and no spec
edited, both versions refuse the same 756 paths. In two of them, `launch.rs` and
`confinement.rs` of `statecraft-home`, 0.34.0 no longer names spec `040`, which
claims symbols there; the owners of the whole file are still named. So a change to
those files outside `040`'s symbols is no longer satisfied by an edit to `040`.

*Exit codes.* The eight other repositories of the family, each with `check`,
`check --fail-on-unresolved` and `lint`, give the same output and exit codes
under both versions, apart from the version string.

*What else 0.34.0 changes that a reader here may meet.*

- **`registry plan` marks a ready spec that is still a draft (spine 240)** in its
  text form.
- **A refusal names shared owners once (spine 242)**, at most eight of them. The
  `--json` form still lists every owner of every path.
- **A stale verdict names an unfinished merge** behind it (spine 241).
- **A hashed input that is not text** now counts through the digest of its
  bytes; before, it was left out.
- **A tool pin passes as dependency-only only when it moves forward** (spine
  239), which is the narrowing the 0.33.0 entry waited for. The rule acts only where `auto_waive_dependency_only` is `true`; it is `false` here.

*The re-index.* No registry shard changes. The codebase index changes the
content hashes in its `inputs.json` and nothing else.

*The library.* The lockfile moves the two spine crates and nothing else. The
declared toolchain floor stays 1.90, which 0.34.0 declares.

*What this does not do.* It adopts none of 0.34.0's optional capabilities, and
no product code or test changes.

**Consequence if rejected.** Both pins return to `=0.33.0` through the same
consented route with a build linking 0.33.0, the lockfile is restored, and
0.33.0 regenerates the index.

### 2027-01-01: 0.36.0

This adoption passes over 0.35.0. `env upgrade` withholds the setup profile when a
repository's exact pin differs from the linked `spec-spine-core`, so the next
release of this product links 0.36.0 and can upgrade a repository pinned to it. The
CLI pin and the linked core move together as one producer identity. The owner
decides this adoption.

The pin moved through spec `033`'s consented route: `init plan . --spine
'=0.36.0'` reported one authored value edit (bytes 1282 to 1289 of
`spec-spine.toml`) and every rendered file unchanged, under plan identity
`spine-init:d5494178…9167`, and `init apply` with that identity wrote it and
recorded it in `.statecraft/environment.json`'s `spinePin`. The binary for that
step was this change's own build, which links 0.36.0.

*Identity.* Tag `v0.36.0` is annotated and signed. `git tag -v` reports a good
ED25519 signature from the producer owner's key (`SHA256:h51+SsiQ…jEg`). It
targets `fcf4ab7f37058927a26d0ab9b67b0129a8286835`.

| Crate | Registry checksum (= downloaded `.crate`, = index, = `Cargo.lock`) |
|---|---|
| `spec-spine-cli` | `e6f428c1…2142` (not in `Cargo.lock`; installed only) |
| `spec-spine-core` | `5966f9e6…43a7` |
| `spec-spine-types` | `9f77df0e…6ab7` |

Each crate records `fcf4ab7f` in `.cargo_vcs_info.json` with no `dirty` flag.
Each unpacked source equals `git archive v0.36.0`'s `crates/<crate>`, and its
`Cargo.toml.orig` equals the tree's. The binary used here is the one from the
producer's attested release for macOS on arm64, `2409cda1…8848`.

*The floor.* `DEFAULT_BYPASS_PREFIXES`, in `couple.rs`, and `cmd_config.rs`, the
other file that names it, are unchanged since `v0.34.0`. The one change in
`couple.rs` makes a function visible inside its crate.

*Coupling.* `couple` gives the same exit code, 0, under 0.34.0 and 0.36.0 over
the fourteen most recent merged changes ending at `41cff1bc`. Each version ran in
its own clone, with shards written by that version. With one line added to every
source, script and document file and no spec edited, both versions refuse the same
823 paths.

*Exit codes.* After a re-index, thirteen other repositories, each with `check
--fail-on-unresolved` and `lint`, give the same exit codes under both versions. The
output is the same too, apart from the version string and one note in one
repository: `L-019` names an acceptance command that holds the old pin as a literal.

*A reader of `--json` (spines 254 and 255).* Read documents move from `0.13.0` to
`0.16.0`, and each has its own `documentVersion`. This product checks the version of
one of them, `scope evaluate`. It decides on `documentVersion`, and 0.36.0 answers
`1.0.0`, which it accepts. The change report of `delta` keeps its `0.3.0`. Verdicts
move from `1.1.0` to `1.2.0`.

*What else 0.35.0 and 0.36.0 change that a reader here may meet.*

- **`lint` warns about a `created` value that is not a date (`L-021`, spine 243).**
  Every spec here has one.
- **A failed write to standard output exits 4, not 3 (spine 245).**
- **`verify` says whose acceptance block ran** when another spec carries it
  (spine 245).
- **`index overlap` compares two specs by territory (spine 244).** It is a read.
- **The index carries `amendment_record` (spine 258).** No spec here uses that key.

*The re-index.* No registry shard changes. The codebase index changes one content
hash in its `inputs.json`, that of `spec-spine.toml`, and nothing else.

*The library.* The lockfile moves the two spine crates, and `serde-saphyr`, the YAML
parser they use, from 3.1.0 to 3.2.0. The declared toolchain floor stays 1.90, which
0.36.0 declares.

*What this does not do.* It adopts none of the optional capabilities of 0.35.0 and
0.36.0, and no product code or test changes.

**Consequence if rejected.** Both pins return to `=0.34.0` through the same
consented route with a build linking 0.34.0, the lockfile is restored, and
0.34.0 regenerates the index.
