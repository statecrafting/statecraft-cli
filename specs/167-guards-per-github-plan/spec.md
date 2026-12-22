---
id: "167-guards-per-github-plan"
title: "What the setup profile's guard rests on per GitHub plan and visibility, said by init before adoption and by doctor --remote after it"
status: approved
implementation: pending
created: "2026-12-18"
summary: >
  Amends specs 002, 012 and 141. The github-actions-rust guard rests on
  GitHub features whose availability depends on the plan and on whether the
  repository is public or private: required status checks, a pinned check
  source, code-owner review, the exception Environment and its reviewers,
  and the merge queue. Each is checked here against GitHub's documentation
  as read on 2026-12-18. The guard falls into three tiers: enforced,
  signature (a private repository on Pro or Team, where the Environment asks
  no one and the owner's signature is the effective guard), and report-only
  (a private repository on GitHub Free, where nothing can require a check and
  the profile can only report). init states the tiers before adoption without
  a remote read; doctor --remote names the repository's tier, reports
  report-only as a finding, and stops calling an absent queue drift. No
  rendered file changes, so no profile revision.
amends:
  - "002-environment-lifecycle"
  - "012-remote-desired-state"
  - "141-owner-signers-required"
extends:
  # The guard block, the queue and ownerAct states below Enterprise Cloud,
  # init's printed guard block, and their tests.
  - { spec: "002-environment-lifecycle", unit: { kind: directory, path: "crates/statecraft-home/" }, nature: additive }
depends_on:
  - "002-environment-lifecycle"
  - "012-remote-desired-state"
  - "067-post-merge-push"
  - "119-signed-owner-exception"
  - "141-owner-signers-required"
obligations:
  - id: "R-1"
    kind: requirement
    text: "doctor --remote reports a guard block beside the per-leaf results: a tier of enforced, signature, report-only or unknown, how it was learned, and one entry per feature of section 3.1 whose state is available, unsupported or unverified with the documentation path behind it; report-only is a finding, signature and unknown are notes."
    anchor: "3-3-doctor-names-the-tier"
  - id: "R-2"
    kind: requirement
    text: "A declared mergeQueue leaf on a private organization repository is unsupported when the tier is signature or report-only and unverified when the tier is unknown; it is drifted only where the queue is available and absent."
    anchor: "3-3-doctor-names-the-tier"
  - id: "R-3"
    kind: requirement
    text: "reviewException.ownerAct is unsupported, not matching, on a report-only repository, whether or not a signer is pinned, with a reason saying no required check makes the signature binding; its other states are unchanged from spec 141 section 3.1."
    anchor: "3-4-the-owner-act-below-the-floor"
  - id: "R-4"
    kind: requirement
    text: "Every init plan that selects github-actions-rust prints a guard block naming the three tiers, what each rests on, the floor, and doctor --remote as the way to learn the repository's tier; the plan performs no remote read."
    anchor: "3-5-init-says-it-before-adoption"
  - id: "I-1"
    kind: invariant
    text: "No template, rendered file, desired-state field, required check or ci-gate rule changes; doctor --remote still writes nothing and reads no secret value; a plan the host does not name, or names in an unlisted word, never yields a tier stronger than its observed answers support."
    anchor: "3-6-what-does-not-change"
  - id: "V-1"
    kind: verification
    text: "Against recorded hosts, doctor --remote yields enforced for a public organization repository and for a private one on a known Enterprise Cloud plan, signature for a private organization repository with readable rulesets and no reviewers rule and a known Team plan, report-only for a private repository whose ruleset and protection reads are refused naming an upgrade, and unknown when the plan cannot be read; the queue and ownerAct states follow R-2 and R-3; an init plan prints the guard block and asks no host."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/src/remote_state.rs"
      - "crates/statecraft-home/src/setup.rs"
---

# 167: What the guard rests on per GitHub plan

## 1. Purpose

The profile's owner exception, and with it every authority change and
ratification, rests on GitHub features the profile does not own. Spec 141
found one failing open: on a private repository below Enterprise the
`statecraft-review-exception` Environment can have no required reviewer, so
the job passes unapproved, and spec 119's signature became the effective
guard. The owner's concern of 2026-12-18 (section 5) is that most customers
are on private repositories on GitHub Team, and learn this only from a
fail-open finding after adoption. This spec states, per plan and visibility,
what the guard rests on and where it stops, and has `init` and `doctor` say
it first.

## 2. Territory

This spec establishes no file. It changes the remote comparison in
`crates/statecraft-home/src/remote_state.rs` (spec 012's code, reached
through spec 002), the plan's text in `crates/statecraft-home/src/setup.rs`,
and their tests. The implementing change declares its `extends` edge on
`crates/statecraft-home/`; a draft declares none. No profile template is
touched.

## 3. Behavior

### 3.1 The features, checked against GitHub's documentation

Each fact below was read on 2026-12-18 from the cited page of
docs.github.com (the "Who can use this feature?" box or the body). "Public"
and "private" are the repository's visibility; "Enterprise Cloud" includes
its internal repositories.

| Feature the guard uses | Where GitHub offers it | Profile today when it is absent | Signature alone sufficient? |
|---|---|---|---|
| Required status checks (`ci-gate`), by branch protection or ruleset | Public on Free and Free for organizations; public and private on Pro, Team and Enterprise Cloud (`/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches`; `.../managing-rulesets/about-rulesets`). Strict, "up to date before merging", is the default (about-protected-branches). | `ci-gate` runs and can fail, and nothing blocks the merge. `requiredChecks` reads `unsupported` when the host's refusal names an upgrade (spec 012 section 5 item 5). | No. The signature is checked by `ci-gate`, and a check nobody requires binds nothing. This is the floor. |
| A required check pinned to a GitHub App as its source | Wherever required checks are: "you can select an app as the expected source"; another source blocks the merge (`.../managing-rulesets/available-rules-for-rulesets`; about-protected-branches). | Comes and goes with the row above. The profile pins GitHub Actions (app 15368). | Not against a workflow edit, on any plan. A `pull_request` run uses the pull request's merge commit, so its workflow (`/en/actions/reference/workflows-and-actions/events-that-trigger-workflows`), and Actions reports checks as a GitHub App (`/en/pull-requests/reference/status-checks`). Our reading, not stated by the docs: a candidate workflow's `ci-gate` arrives from the pinned App. Spec 119 section 4 already names this limit. |
| Code-owner review over the governed paths | Public on Free and Free for organizations; public and private on Pro, Team, Enterprise Cloud (`/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners`). Required through branch protection or a ruleset. | `codeOwnerReview` leaves read as for required checks. | It is what closes the workflow edit above: a code owner's approval on `statecraft-ci.yml`. Whether the author's own approval counts was not confirmed (section 5). |
| The exception Environment exists | Private or internal needs Pro, Team or Enterprise; Free can configure environments only for public repositories. A workflow naming a missing environment creates one with no protection rules (`/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments`). | `reviewException.environment` is `drifted` when absent. What a Free private run does with the reference is unconfirmed (section 5). | Irrelevant below the floor; above it, see the next row. |
| Environment required reviewers | On Free, Pro or Team, public only (`/en/actions/reference/workflows-and-actions/deployments-and-environments`; manage-environments). Enterprise Cloud private is implied by that exclusion, not stated. | The job succeeds unapproved (spec 141 section 1). `reviewers` read `unsupported` on a personal repository and `unverified` on a private organization one; `ownerAct` is `matching` with a signer pinned. | Yes for the owner act, given required checks and an unedited workflow: the approval is vacuous and the signature carries it (spec 141). |
| Prevent self-review | No separate availability statement; documented as an option of required reviewers (deployments-and-environments). | As required reviewers. | As required reviewers. |
| Merge queue | Any public repository owned by an organization; private repositories owned by organizations on Enterprise Cloud (`/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue`). Never a personal repository. | No `merge_group` run, so spec 119 R-4's re-verification never happens. `mergeQueue` is `unsupported` on a personal repository but `drifted` on a private Team organization repository, where rulesets read fine. | Yes for the head it signs, provided the check is strict: the queue's other benefit is "the same" as strict checks (managing-a-merge-queue). |

The profile renders none of these and relies on none of: required signed
commits, deployment branch policies, wait timers, custom deployment
protection rules, or Actions OIDC (the templates request no `id-token`).
Admin bypass of branch protection is the default on every plan
(about-protected-branches) and is not a plan matter; it stays out of scope.

Three facts the pages left unconfirmed, what a Free private run does with a
job that names an environment, whether a candidate workflow's check arrives
from the pinned App, and whether a pull request's author can satisfy its own
code-owner review, are measured on throwaway repositories before the
implementing change lands (section 5). Until then the last column of those
rows is our reading, and the tier logic of section 3.3 depends on none of
them. The other three, the about-rulesets conflict, Environment reviewers on
Enterprise Cloud private, and prevent self-review's availability, stay as
this table states them.

### 3.2 Three tiers and the floor

| Tier | Repositories | The owner act rests on |
|---|---|---|
| `enforced` | Public, any plan; private on Enterprise Cloud. | Required `ci-gate`, code-owner review, the Environment's reviewer, the signature, and the queue where it is an organization repository. |
| `signature` | Private on Pro (personal) or Team (organization). | Required `ci-gate`, code-owner review and the signature. The Environment approval is vacuous; there is no queue, so strict checks stand in for it. |
| `report-only` | Private on GitHub Free, personal or organization. | Nothing that can block a merge. `ci-gate` still runs and reports. |

**The floor** is the ability to require a status check. Below it, the
profile cannot enforce anything and can only report: no signature, review or
Environment substitutes, because each is read only by a check no rule
requires.

### 3.3 doctor names the tier

`doctor --remote` adds a `guard` block to `remoteState`, outside the leaf
list, so no existing leaf, count or summary changes:

- `tier`: `enforced`, `signature`, `report-only` or `unknown`;
- `learnedFrom`: `answers`, `plan`, or `none`;
- `features`: one entry per row of section 3.1, each `available`,
  `unsupported` or `unverified`, with the documentation path and the
  consequence line of that row.

It reuses reads `doctor --remote` already makes, in this order:

1. `GET /repos/{owner}/{repo}`: `private` and the owner's type. Public is
   `enforced`.
2. A ruleset or branch-protection read on a private repository that the host
   refuses naming an upgrade (spec 012 section 5 item 5) is `report-only`,
   whatever else is read.
3. Otherwise the plan: `GET /orgs/{org}` `plan.name` for an organization,
   `GET /user` `plan.name` when the authenticated user owns the repository.
   The org's plan is shown only to an organization owner, to a classic token
   with `admin:org`, or to an App with the Organization plan permission
   (`/en/rest/orgs/orgs`, read 2026-12-18). The page does not list the values
   of `plan.name`, so the product decides a tier from a plan name only once
   the owner has measured that name on a real account, and lists none until
   then; any other name, or none, decides nothing (section 5).
4. With no answer that decides, the tier is `unknown`.

A `required_reviewers` rule seen on a private repository decides nothing: a
repository made private keeps its protection rules but they "will be
ignored" (manage-environments), so the rule may be listed and inert.

`report-only` is a finding: the reason names the floor and the remedy (a
plan with required checks on private repositories, or a public repository).
`signature` is a note, not a finding (section 5), naming the vacuous
Environment and the absent queue, and the risk that, unless the repository
keeps GitHub's default strict setting, a signed head can merge onto a base
that moved after `ci-gate` judged it (spec 012's `requiredChecks` declares no
strictness).
`unknown` is a note naming what could not be read.

The `mergeQueue` leaves of spec 012 section 3.3 rule 4 change on a private
organization repository: `unsupported` under `signature` or `report-only`,
`unverified` under `unknown`, and `drifted` only where the queue is available
and missing.

### 3.4 The owner act below the floor

Spec 141 section 3.1 makes `reviewException.ownerAct` `matching` whenever a
signer is pinned. On a `report-only` repository it is `unsupported`, signer or
not: the reason says the signature is verified by a check that no rule
requires. Every other row of spec 141's table is unchanged.

### 3.5 init says it before adoption

`init` performs no remote read (spec 012 section 3.2, unchanged), so it cannot
know the tier. Every plan that selects `github-actions-rust` prints, after the
prerequisites:

```text
guard      what the owner act rests on depends on the GitHub plan and visibility
             enforced     public, or private on Enterprise Cloud: required checks, code owners, Environment reviewer, signature
             signature    private on Pro or Team: required checks, code owners, signature; the Environment approval asks no one
             report-only  private on GitHub Free: nothing can require a check; the profile can only report
             run `statecraft doctor --remote` after adoption to learn this repository's tier
```

Below the floor `init` only reports: it takes no declared plan, and
neither warns from one nor withholds the profile (section 5); the
`report-only` finding of `doctor --remote` follows adoption.

### 3.6 What does not change

No template, rendered file or desired-state field changes, so the profile's
identity and revision stay as they are; no required check, `ci-gate` rule or
signature rule changes; `doctor --remote` writes nothing and reads no secret.
A plan name the product does not list never yields a tier stronger than the
observed answers.

### 3.7 Revision

Spec 141 took a revision because `ci-gate.sh` changed, and spec 159 because
the CI workflow did: under spec 012 section 5 item 1 "a changed byte is a
different revision" of the rendered profile. This spec changes `init`'s
printed plan and `doctor`'s report, which are this product's output, not
bytes the profile renders, so it takes no revision and adds no obligation
line. The tier is observed, never declared in the desired state (section
5).

## 4. Out of scope

- Changing any guard, adding a required check, or failing a job below the
  floor.
- Writing remote state; `doctor` still only reads (spec 012).
- GitHub Enterprise Server, and legacy plans the documentation excludes.
- Admin bypass, and how the owner keeps the signing key (spec 119 section 4).
- Closing the workflow-edit limit of spec 119 section 4 by a new mechanism.

## 5. Resolved decisions

**2026-12-18 (owner's direction, relayed for the owner): say where the guard
stops, up front.** Many customers will have private repositories on GitHub
Team, not Enterprise, where a required reviewer on an Environment cannot be
set, so the review-exception Environment passes unapproved. State what the
profile's guards rest on per plan and repository visibility, and make `init`
and `doctor` say it before adoption instead of only finding a fail-open
exception afterwards (spec 141). The direction was relayed by the supervising
session; the choices below it are section 6's.

**2026-12-18 (drafting): every availability fact is the documentation's.**
Each row of section 3.1 cites the page it was read from on 2026-12-18; a
belief the pages did not confirm is section 6 item 5, not a row. One page
disagrees with itself: about-rulesets' body says rulesets are "for customers
on GitHub Team and GitHub Enterprise plans", while its availability box,
like available-rules-for-rulesets', also names Free (public) and Pro. The
box is used, and item 5 records the conflict.

**2026-12-19 (owner's decision): the open items as recommended.** Item 1:
`init` only reports below the floor, with `doctor --remote`'s finding, and
takes no declared plan (section 3.5). Item 2: no profile revision; the tier
is observed, never rendered into the desired state (section 3.7). Item 3:
observed answers decide first, and a plan name decides only once the owner
has measured it on a real account, so none is listed yet and an unreadable
or unlisted plan is `unknown` (section 3.3). Item 4: `signature` is a note,
not a finding (section 3.3). Item 5: facts (iv) to (vi) are measured on
throwaway repositories before the implementing change lands, and (i) to
(iii) stay as section 3.1 states them. Item 6: strict checks are not
declared here; the `signature` note names the risk, and declaring them is
its own spec if wanted.

**2026-12-19 (implementation): the measured plan names are a table the
tests supply.** `MEASURED_PLANS` in `remote_state.rs` is the product's list
of `plan.name` values and is empty, so the product decides no tier from a
plan name (section 3.3); `compare_with_plans` takes the table, and the tests
of V-1 pass a recorded host's names for the "known" Team and Enterprise
Cloud plans. Adding a name once measured is an edit of that list. R-2 is
applied as written: under `unknown` the queue leaves of a private
organization repository are `unverified` even where a queue rule is
observed, because section 3.3 names no queue signal among the answers that
decide. A personal repository's plan is read from `user` only when its
login is the repository's owner.

## 6. Open for the owner

Each item was closed by the owner on 2026-12-19 (section 5) as its
recommendation read; each is kept as a numbered item so references to it
hold.

1. **What `init` does below the floor.** Closed: it only reports.
2. **Whether a revision is needed.** Closed: none.
3. **Where the plan is learned, and what if it cannot be read.** Closed:
   observed answers first, then only measured plan names, else `unknown`.
4. **Whether `signature` is a finding.** Closed: a note.
5. **What the documentation left unconfirmed.** Closed: (iv) to (vi)
   measured before the implementation lands, (i) to (iii) kept as stated.
6. **Strict checks where the queue is unsupported.** Closed: left
   undeclared, the risk named in the `signature` note.

## Verification

Each line is one command; the tests are written by the implementing change.
The host is a recorded fake, as spec 012's comparison tests use.

```verify:cli
cargo test -p statecraft-home --locked --test remote_desired_state the_guard_tier_
cargo test -p statecraft-home --locked --test remote_desired_state the_queue_below_enterprise_
cargo test -p statecraft-home --locked --test remote_desired_state the_owner_act_below_the_floor_
cargo test -p statecraft-home --locked --test setup_workflows the_plan_prints_the_guard_block
```
