---
id: "086-declared-runner"
title: "Setup profile revision 33: the managed jobs run on the runner the project declares"
status: approved
implementation: complete
created: "2026-12-03"
summary: >
  Amends spec 002's setup profile. Every job of the two managed workflows is
  rendered with `runs-on: ubuntu-latest`, and no parameter says otherwise. A
  repository that must run its checks on its own runner edits the rendered
  workflows by hand, and from then on every upgrade reports both files as
  customized and stops: the statecraft platform repository has stayed at
  revision 15 since it moved to a self-hosted runner. Revision 33 adds one
  setup parameter, `ci.runner`, a hosted runner name or a list of runner
  labels, rendered into every `runs-on` of both managed workflows. Absent, the
  workflows are revision 32's byte for byte.
amends:
  - "002-environment-lifecycle"
extends:
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
obligations:
  - id: "R-1"
    kind: requirement
    text: "The setup parameter ci.runner is either one runner name or a list of one to eight runner labels, each of 1 to 64 characters from letters, digits, dot, underscore and hyphen; any other value refuses the plan, naming the parameter and the entry."
    anchor: "3-1-the-parameter"
  - id: "R-2"
    kind: requirement
    text: "Every runs-on of the two managed workflows is rendered from ci.runner, the same value in every job; no job of a managed workflow names a runner any other way."
    anchor: "3-2-what-is-rendered"
  - id: "I-1"
    kind: invariant
    text: "With ci.runner absent the rendered workflows are revision 32's byte for byte."
    anchor: "3-2-what-is-rendered"
  - id: "R-3"
    kind: requirement
    text: "A recorded ci.runner is preserved on upgrade as every recorded parameter is, and a plan whose ci.runner is not ubuntu-latest carries a remote obligation that names the runner and states what the managed jobs need of it."
    anchor: "3-3-upgrade-and-what-the-plan-says"
  - id: "R-4"
    kind: requirement
    text: "A workflow that differs from revision 32's rendering only in its runs-on values and in comment lines, with one runs-on value in every job, is upgraded with that value recorded as ci.runner and is not reported as customized; any other difference is customized, as today."
    anchor: "3-4-a-hand-edited-runner-is-recovered"
  - id: "V-1"
    kind: verification
    text: "A plan with no ci.runner renders revision 32's workflows; a name and a label list each appear in every runs-on of both workflows and nowhere else; an empty list, nine labels, an empty label and a label with a space, a quote, a newline or a dollar sign each refuse; a recorded value survives an upgrade; a revision 32 project whose two workflows were edited only in runs-on upgrades with the value recorded, and one edited elsewhere as well is customized."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/setup.rs"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ci.yml"
      - "crates/statecraft-home/profiles/github-actions-rust/workflows/statecraft-ai-review.yml"
---

# 086: Setup profile revision 33: the managed jobs run on the runner the project declares

## 1. Purpose

The setup profile `github-actions-rust` renders two workflows,
`statecraft-ci.yml` and `statecraft-ai-review.yml`. Every job in them is
written `runs-on: ubuntu-latest`, nine times in the first and once in the
second, and the profile has no parameter for it.

A repository cannot always use a hosted runner. The statecraft platform
repository lost its hosted minutes and moved every job to
`runs-on: [self-hosted, Linux]` by editing both rendered files. Both files
are in the authority set and are verified by digest, so since that edit every
`init plan` there reports

```
setup      conflict (customized) .github/workflows/statecraft-ci.yml [authority set]
setup      conflict (customized) .github/workflows/statecraft-ai-review.yml [authority set]
```

and the result is `partial`. That repository is at revision 15. It has none
of revisions 16 to 32: no supply-chain jobs, no finding severities, no
retried downloads, no policy-isolation classes. The choice it faces is to
re-apply a hand edit over every upgrade or to stay behind, and it stayed
behind.

A runner is a fact about where a repository's checks may run. It belongs in
the declaration with the repository's other facts, where an upgrade keeps it.

## 2. Territory

The profile's two workflow templates, the parameter table, the plan's
obligations and the upgrade's customization check, all in
`crates/statecraft-home/`. No other crate changes. Nothing here changes what
any job does once it is running.

## 3. Behavior

### 3.1 The parameter

`ci.runner` is a setup parameter of the profile, supplied and recorded as
`ci.code.free_disk` and the others are (spec 002's setup input, and the
project declaration that records an operator's choice).

Its value is one of:

- a string: one runner name, such as `ubuntu-latest` or `ubuntu-24.04`;
- a list of one to eight strings: runner labels, all of which a runner must
  carry, such as `["self-hosted", "Linux"]`.

Each name or label is 1 to 64 characters, each a letter, a digit, `.`, `_`
or `-`. The alphabet is what lets the value be written into YAML without
quoting rules deciding anything: no expression, no space, no quote and no
line break can be carried in it. A value of any other shape, a list that is
empty or longer than eight, and an entry outside the alphabet or the length
each refuse the plan (exit 2), naming `ci.runner` and, for an entry, which
one.

Absent, the value is the string `ubuntu-latest`. A list is not sorted and
not deduplicated: it is rendered as given, because the declaration is the
record of what the operator wrote.

A runner group and a matrix of runners are not expressible. Section 4 says
why.

### 3.2 What is rendered

Every `runs-on` in both managed workflows is rendered from the one value: a
string as `runs-on: <name>`, a list as `runs-on: [<label>, <label>]` in flow
form with a comma and one space between entries. Every job gets the same
value. No managed job names a runner by any other means, and the templates
hold no literal runner name.

With `ci.runner` absent the two workflows are revision 32's, byte for byte.
This is the property the upgrade of every project that never set the
parameter rests on: its plan replaces nothing in either workflow but the
revision it names.

A project-owned workflow is not touched: the reusable workflow of an
external `ci.code` (revision 14) names its own runner, and so does any
workflow the profile did not render.

### 3.3 Upgrade and what the plan says

A recorded `ci.runner` is preserved by an upgrade as every recorded
parameter is, and appears in the plan's parameter lines as `(recorded)`.

When the value is anything other than the string `ubuntu-latest`, the plan
carries one remote obligation. It names the runner as rendered and states
what the managed jobs assume of it, which a hosted `ubuntu-latest` image
provides and nothing here can check:

- Linux on x86-64, because the pinned tool archives of revision 22 are
  x86-64 Linux builds verified by digest;
- `bash`, `git`, `curl`, `tar`, `jq`, `sha256sum` and `gh` on the path, and
  a Rust toolchain installable by `rustup`;
- a clean checkout directory for each job;
- for a self-hosted runner, that the repository does not run pull requests
  from forks on it, since a job on a self-hosted runner executes the pull
  request's code on a machine the owner keeps.

The obligation is a statement, as every remote obligation is: local
initialization performs no remote read, and `doctor --remote` is where a
remote fact is asked.

`ci.runner` beside an external `ci.code` is allowed. It then governs every
managed job except the code the project's own workflow runs.

### 3.4 A hand-edited runner is recovered

A project that already edited its runner by hand must be able to leave that
state without a second hand edit. During a plan, a managed workflow whose
current bytes differ from the bytes the project's recorded revision rendered
is compared once more, after two normalizations of both sides:

1. every line whose first non-blank character is `#` is removed;
2. the value of every `runs-on:` key at job level is replaced by one fixed
   token.

If the two then agree, every job of the file carries the same `runs-on`
value, that value parses under section 3.1, and both managed workflows give
the same value, the plan does not report the files as customized. It records
the value as `ci.runner`, renders the intended revision with it, and says in
one line that the runner was recovered from the workflows and what it is.

If any condition fails, the file is customized exactly as today: reported,
left alone, its intended bytes written beside the state. A difference
outside `runs-on` and comment lines is never recovered, and an explicit
`ci.runner` in the setup input that disagrees with the files is a
customization too, since the plan cannot know which the operator means.

The recovery reads only the project's own files and its recorded revision's
rendering. It widens nothing: the result is a workflow this profile renders
from a declared parameter, verified by digest from then on.

## 4. Out of scope

- A runner group (`runs-on: { group: ... }`) and per-job runners. One value
  for every job is what the observed need is, and a second shape doubles what
  the recovery of section 3.4 must recognize.
- Running the pinned tools on a runner that is not x86-64 Linux. That is a
  change to revision 22's pins, in spec 044.
- Serializing builds across workflows on one runner. The platform's runner
  has killed a linker when the managed `code` job and a project-owned
  workflow built at once. The managed `code` job already holds a concurrency
  group per pull request (revision 18) and a job holds one group, so this
  needs a design of its own.
- Adopting revision 33 anywhere, the platform repository included.

## 5. Resolved decisions

**2026-12-03: a parameter, not a tolerated edit.** The alternative is to
teach the upgrade to carry any hand edit of `runs-on` forward without
recording it. The file would then differ from what the declaration renders,
and the digest that verifies a managed file would have to be computed around
the edit. A recorded parameter keeps one rule: a managed file is what the
profile renders from the declaration.

**2026-12-03: a closed alphabet instead of quoting.** A runner label reaches
a workflow file that is in the authority set. Quoting an arbitrary string
correctly for YAML and for the expression syntax is a place to be wrong;
refusing every character that would need quoting is not.

**2026-12-03: recovery is narrow.** Only `runs-on` values and comment lines
may differ, because that is the edit that was made and the only one whose
meaning the profile can now express. A wider recovery would adopt edits the
declaration cannot record.

**2026-12-03: the fork warning is an obligation, not a refusal.** Whether a
repository is public and whether it runs fork pull requests are remote
facts. The plan performs no remote read, so it states the condition and
leaves the check to `doctor --remote`.

**2026-12-03: choices made in the implementation, which the text left
open.** A letter and a digit are ASCII. A list entry that is not a string
refuses, named by its position, counted from one; a refusal prints the entry
escaped, on one line. The name `-` alone refuses although it is in the
alphabet, because `runs-on: -` is not a YAML scalar; `-` as a label of a
list is accepted. The policy document records the value as
`parameters.runner`, and the plan lists `ci.runner` among its parameters,
default included. Besides the conditional obligation of section 3.3, every
plan carries a `revision 33:` line among its obligations, as each revision
before it does. The conditional obligation is the plan's, not the policy
document's.

In section 3.4, a `runs-on` at job level is a line that begins with four
spaces and `runs-on:`, and its value is the rest of that line, read as the
profile writes one: a bare name, or bare labels between `[` and `]` with any
spacing around the commas. A quoted value, a trailing comment, labels in
block form and a runner group do not read, so the file is customized. The
bytes the recorded revision rendered are known two ways. Where the file with
the recorded runner written back into every `runs-on` has the digest the
manifest records, only `runs-on` values differ, whatever revision wrote the
file; this is what recovers a project older than revision 32. Where comment
lines differ as well, the recorded rendering is needed as text: it is
rendered from the templates this build holds, under the recorded revision,
identity and parameters, and used only when its digest is the recorded one,
which holds from revision 32 on. An older project whose comment lines were
also edited stays customized. Recovery needs every managed workflow to be
the profile's and to name the same runner, an unedited one included, so one
workflow moved to a runner while the other was left alone is customized. A
`ci.runner` the plan is given, recorded or supplied, that agrees with the
files recovers them; one that disagrees is a customization. A workflow that
already has the bytes this plan renders with its runner counts as agreeing,
so an apply of the recovery interrupted between the workflows and the
manifest plans the same again. The recovered value is shown as `recorded` in
the parameter lines, beside the one line that names it. A profile that is
withheld recovers nothing.

Revision 32 is rebuilt in the tests from the two workflow templates captured
byte for byte from main at 82e0a34f, under `tests/support/profile-r32/`.

## Verification

Each line is one command.

```verify:cli
cargo test -p statecraft-home --test setup_workflows the_runner_parameter
cargo test -p statecraft-home --test setup_upgrade a_revision_thirty_two_project_upgrades_to_revision_thirty_three
cargo test -p statecraft-home --test setup_upgrade a_hand_edited_runner
```
