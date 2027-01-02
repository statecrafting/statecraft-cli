---
id: "223-what-a-delegated-acts-checkpoint-shows"
title: "What the checkpoint and the grant's expiry show in a delegated act's bundle, and what has to be there before the gate admits one"
status: draft
implementation: n-a
created: "2027-01-02"
summary: >
  Clarifies spec 172 section 3.6. The scope of the checkpoint in a delegated
  act's bundle, and that the bundle's revocations and policy links are
  complete, are the word of whoever made the bundle. The grant's expiry bounds
  when an act can be made, and not how long it passes. The gate admits no
  delegated act on a pull request before a later spec lets the end of the
  delegate's power reach the acts made before it. No code changes.
amends:
  - "172-signed-act-verification"
depends_on:
  - "172-signed-act-verification"
obligations:
  - id: "R-1"
    kind: requirement
    text: "What is said of a delegated act's bundle claims no more than section 3.1: the checkpoint's scope and the completeness of the revocations and policy links are the word of whoever made the bundle, and the grant's expiry bounds when an act can be made, not how long it passes."
    anchor: "3-1-what-the-bundle-shows"
  - id: "R-2"
    kind: requirement
    text: "No release's gate admits a delegated act on a pull request before a later approved spec says how the end of the delegate's power reaches an act made before it, and that spec is built."
    anchor: "3-2-before-the-gate-admits-one"
---

# 223: What a delegated act's checkpoint shows

## 1. Purpose

Spec 172 section 3.6 lists what the gate verifies in the bundle of a delegated act, and ends
with what the gate cannot know. That last part names two bounds, the grant's expiry and the
24 hours of item 7, and says more of both than they show. This spec says what each one
shows.

No gate admits a delegated act on a pull request today: no grant can name one, and no verb
reads the bundle.

## 2. Territory

None of its own. It changes no code.

## 3. Behavior

### 3.1 What the bundle shows

In place of the paragraph of spec 172 section 3.6 that begins "What the gate cannot know":

> The gate cannot know of a revocation or a policy link that the bundle does not carry. That
> the bundle carries all of them is the word of whoever made it, and so is the scope the
> checkpoint is of. The grant's expiry bounds when an act can be made. It does not bound how
> long an act that was made passes.

The gate's checks stay as they are. Item 4 compares the grant's expiry with the act's own
time. Item 7 compares that time with the checkpoint's. Neither reads the time at which the
gate runs.

### 3.2 Before the gate admits one

A delegate's power ends by a revocation, by a policy, by the end of the grant, or when the
person who granted it loses the role the grant rests on. Its end is to reach an act that was
made before it, as long as the pull request is not merged.

> No release's gate admits a delegated act on a pull request before a later approved spec says
> how that end reaches such an act, and that spec is built.

This is a condition beside the ones spec 172 has. An act of the owner is not concerned.

## 4. Out of scope

- The form in which the gate learns that the power still stands. The later spec defines it,
  in agreement with the platform.
- A cell that does not say what it knows. Spec 172 names that limit, and it stays.

## 5. Resolved decisions

**2027-01-02 (owner): the end of a delegate's power also stops an act made before it, while the
pull request is not merged.** Whoever takes the power away because of what the delegate did
wants its waiting approvals to fall too. Cost: a delegated act on a pull request waits for
another form of the bundle, which the cell has to keep fresh while the pull request is open.

**2027-01-02 (drafting): item 7 stays as it is until then.** The form that replaces it changes the
bundle once, for both readers. Cost: until then a check is run that shows no more than section
3.1 says.

## 6. Open for the owner

Whether sections 3.1 and 3.2 stand as written. Recommended: yes.

## Verification

None. The text changes no behavior.
