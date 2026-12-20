---
id: "174-finding-identity"
title: "AI review findings carry an identity over path, category and the cited head line, so an owner's review exception can carry across a rebase when the findings are the same in substance"
status: draft
implementation: pending
created: "2026-12-19"
summary: >
  Amends spec 068. Each finding in the review's evidence record gains an
  identity: SHA-256 over its path, its category and the normalised text of
  the head line it cites, with the summary, the severity and the line number
  left out. The record also carries the sorted identity set. Spec 172's owner
  review.exception binds the findings member as bytes, so it carries across
  a rebase only on byte-identical findings; this spec gives the platform a
  second value to bind, the identity set's digest, and asks for it. The
  identity is only as stable as the model's agreement with itself.
amends:
  - "068-finding-severity"
depends_on:
  - "024-review-budget-and-ratification"
  - "062-review-verdict-status"
  - "068-finding-severity"
obligations:
  - id: "R-1"
    kind: requirement
    text: "Every finding in the evidence record carries identity, 64 lowercase hex: SHA-256 of the bytes statecraft/finding-identity/v1, LF, the path as recorded, LF, the category as recorded after spec 068's normalisation, LF, and either line: followed by the normalised text of the cited line read from the reviewed head, or none when the finding cites no line or the line cannot be read at the head; the summary, the severity, the line number and spec 068's id are not hashed."
    anchor: "3-1-the-identity"
  - id: "R-2"
    kind: requirement
    text: "The cited line is line N, counted from 1, of the path's blob at the reviewed head, without its line terminator; it is normalised by removing a trailing CR, removing leading and trailing spaces and tabs, and replacing every inner run of spaces and tabs with one space; a path absent at the head, a null line, a line below 1 or beyond the blob's last line reads as none."
    anchor: "3-2-the-cited-line"
  - id: "R-3"
    kind: requirement
    text: "The evidence record carries findingIdentities, the findings' identities sorted ascending with duplicates kept, an empty list for no-findings; its digest is SHA-256 of each identity followed by LF, in that order, written as 64 lowercase hex, and is computed from the identities alone, never from the record's formatting."
    anchor: "3-3-the-identity-set-in-the-record"
  - id: "I-1"
    kind: invariant
    text: "The identity changes no existing rule: spec 068's id, its review notes and its severity rule, spec 062's check run and review status, and spec 172's verdict and findings digests are computed as before over the record as it is written; an act that binds the findings member's bytes is admitted on exactly the heads it is admitted on today."
    anchor: "3-4-what-does-not-change"
  - id: "R-4"
    kind: requirement
    text: "Until the platform both defines a review.exception subject member that binds the identity set's digest (section 3.6, P-1) and shows on the confirming card, for every act that carries it, each accepted finding's path, category and cited line text with the disclosure of section 3.5 (P-2), no gate admits an act by comparing identities; once both hold, an owner review.exception that carries that member is admitted on a head whose tree differs from its tree only when its content equals the digest ci-gate computes for that head and base and its identity digest equals the digest of the head's record's findingIdentities, and a delegated act never carries over."
    anchor: "3-5-the-carry-over-it-allows"
  - id: "V-1"
    kind: verification
    text: "Step tests run ai-review.sh with a stubbed reviewer: two reviews of one head whose findings differ only in summary, severity or line number while citing the same line text yield the same identities and set digest; a different path, category or cited text, a moved cited line whose text changed, and an added, removed or split finding change the set digest; whitespace-only differences in the cited line do not; a null line, a deleted path and a line beyond the blob read as none; spec 068's ids and notes and the findings digest behave as before."
    anchor: "verification"
    inputs:
      - "crates/statecraft-home/profiles/github-actions-rust/scripts/ai-review.sh"
      - "crates/statecraft-home/tests/setup_workflows.rs"
---

# 174: an identity for AI review findings

## 1. Purpose

Spec 172 section 3.5 binds an owner's `review.exception` to the head's tree
and, for a rebase, to `content` (spec 169's digest) and `findings`, the
SHA-256 of the accepted verdict's findings member as the record carries it
(platform PR #244, statecrafting/statecraft main 75353eb8). A re-review of
a rebased head re-asks the model, which rewords its summaries, so the bytes
differ and the owner's phone approval is void even when the findings are
the same ones. Spec 172 section 5 names the cause: "no finding has an
identity that survives a re-run". This spec defines one.

**Status: draft, for the owner to ratify.** Its carry-over half also waits
on the platform (section 3.6).

## 2. Territory

The review script's identification step and the evidence record it writes
(spec 024, the profile's `ai-review.sh`, where spec 068 section 3.2 already
computes each finding's `id`). This spec establishes no file; the
implementing change declares its `extends` edges and takes the next free
profile revision when it is built.

## 3. Behavior

### 3.1 The identity

After spec 068 section 3.1 normalises a finding's category, the script
computes its `identity` as R-1 states. What the finding is about is approximated by where it points
and what kind of defect it names. The summary is left out because a re-run
rewords it; the severity because the model grades the same defect
differently across runs; the line number because a rebase moves lines
while their text stays.

### 3.2 The cited line

The model cites one line per finding (the prompt's `"line": <number or
null>`). The script reads that line from the path's blob at the reviewed
head, never from the diff or the base, and normalises it as R-2 says, so a
re-indented or re-wrapped line keeps its identity only when its words and
their order are unchanged. A finding with no readable line hashes `none`;
two such findings at one path and category share an identity, which the
set keeps as a duplicate.

### 3.3 The identity set in the record

The record carries each finding's `identity` beside its `id`, and the
top-level `findingIdentities`, sorted ascending with duplicates kept, so a
finding split in two, or a second finding at the same line, changes the
set. Its digest (R-3) is over the identities alone, so it does not depend
on how `jq` lays out the record. The record grows by about 140 bytes per
finding, inside spec 062's check run output limit, which still refuses a
record over it rather than truncating it.

### 3.4 What does not change

Spec 068's `id` keeps the summary and still answers review notes: an
identity is derived from the diff and the head alone, so it could be
written before the review runs, which spec 068 section 5 rules out for a
note. Spec 172's `verdict` and `findings` digests stay computable exactly
as section 3.5 defines them: the findings member is still in the record,
with `identity` among its members, and its bytes are hashed as they stand.
A record written before the revision has no `identity`, so an act over it
does not carry to a head reviewed after the upgrade: the owner is asked
once more.

### 3.5 The carry-over it allows

With the platform's member (section 3.6), an owner `review.exception` on
a rebased head is admitted when `content` is unchanged and the identity
digest is unchanged, where today `findings` must be. The byte-identical
rule stays as one route: an act that carries only `findings` is judged as
spec 172 judges it. The identity relaxes nothing for a delegated act or for
`repository.authority`, which bind the tree only, nor for spec 068's
answered findings or spec 166's completion rule, which read this run's
verdict word.

**The limit.** The identity is stable only to the extent the model agrees
with itself. A re-review that cites the neighbouring line, files the defect
under another category, splits or merges findings, or raises one finding
more or fewer, changes the set, and the owner is asked again. That fails
closed. The opposite error does not: a re-review that names a different
defect at the same path, in the same category and on a line with the same
normalised text carries the owner's approval to a finding the owner did not
read. The confirming card must say so beside spec 172 section 3.5 rule 4's
other disclosures, so the carry-over waits on P-2 as well as P-1 (R-4).

### 3.6 What the platform is asked for

- **P-1.** Add an optional member to `review.exception`'s subject, named by
  the platform (this spec says `finding_ids`), holding the identity set's
  digest of R-3, and amend 021 section 3.5's carry-over so an owner act
  carrying it is admitted on a rebased head when `content` and that member
  are unchanged. `findings` and `verdict` keep their definitions, so an act
  issued before the member exists is judged as today.
- **P-2.** For every act that carries P-1's member, show on the confirming
  card the cited path, category and line text of each accepted finding and
  section 3.5's disclosure, so the owner approves what the identity binds
  and not only the summaries. P-1 without P-2 enables nothing.

## 4. Out of scope

- Answering a review note by identity, or any change to spec 068's id.
- Matching findings by meaning (embeddings, a second model call, fuzzy
  text): a judgement the gate cannot recompute.
- Carrying the review verdict itself across a rebase; the review runs again
  on every head.

## 5. Resolved decisions

**2026-12-19: drafted from the coordinator's agreed scope.** The scope
named the identity's inputs (path, category, the normalised cited head
lines, with summary and severity excluded), its limit, and that the draft
decide how the set enters the record and what `findings` binds. This draft
leaves `findings` as the platform defines it and adds a second member
rather than redefining it, because a redefinition would change the meaning
of acts already issued under PR #244.

## 6. Open for the owner

1. **What the act binds for the identity set.**
   (a) A new optional subject member for the set's digest (P-1), `findings`
   unchanged.
   (b) Redefine `findings` as the set's digest.
   (c) Carry the accepted record in the act's bundle and let the gate
   recompute both sets, with no new member.
   **Recommendation:** (a). It keeps every issued act's meaning and gives
   the gate one value to compare.
   **Consequence:** with (b), an act issued under PR #244 changes meaning;
   with (c), the bundle grows and the platform still has to amend its
   carry-over rule.
2. **Severity in the identity.**
   (a) Leave it out, as the scope agreed.
   (b) Include it, so a re-review that raises a finding's severity asks the
   owner again.
   **Recommendation:** (a). The owner accepted the defect, and severity is
   the least stable of the model's answers.
   **Consequence:** with (a), a finding accepted as `low` can carry over as
   `high` unseen; with (b), a regraded but unchanged finding voids the
   approval.
3. **One line or a window.**
   (a) The cited line only.
   (b) The cited line with one line either side, which tells repeated lines
   such as a lone `}` apart.
   **Recommendation:** (a). A window changes the identity whenever a
   neighbouring line is edited, which a rebase often does.
   **Consequence:** with (a), two findings on identical lines of one file
   collide and are told apart only by the set's duplicates.

## Verification

No command is declared until the implementing change writes the tests V-1
names; a filter that matches no test passes with none run.
