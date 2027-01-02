---
id: "224-the-program-that-decides"
title: "A machine a person has named decides a waiting review under that person's grant: one revision, one answer, signed with its own key, and whatever is unclear goes to the person"
status: approved
implementation: in-progress
created: "2027-01-02"
summary: >
  The command line's half of a delegated decision. `delegate decide` reads one
  registered revision and its evidence from the cell, lets a closed-off model
  session form an answer, and signs the act the cell returns with the
  machine's own key. It decides nothing that is critical, erased, unsigned or
  contradicted by a finding: those go to the person, with the reason. Its two
  secrets stay in the host directory and never reach the model session. No
  release carries it before the platform's matching texts are in force.
amends:
  - "006-command-surface"
  - "116-question-judge-runner-and-inputs"
  - "154-delegated-run-lifecycle"
extends:
  # The verbs and their tests.
  - { spec: "006-command-surface", unit: { kind: directory, path: "crates/statecraft-cli/" }, nature: additive }
depends_on:
  - "006-command-surface"
  - "038-hosted-client"
  - "082-judges-and-decision"
  - "116-question-judge-runner-and-inputs"
  - "123-run-record-submission"
  - "127-host-signing-key"
  - "150-host-request-and-commit-key"
  - "154-delegated-run-lifecycle"
  - "170-admission-policy-v3"
  - "184-delegated-decision-names-delegate"
  - "217-renewal-and-revocation"
  - "219-every-author-and-every-finding"
  - "222-a-replaced-acceptance-keeps-its-author"
obligations:
  - id: "R-1"
    kind: requirement
    text: "`delegate decide` takes one registered revision, makes at most one decision and ends; only a person or a timer that person set up starts it, and no run, loop, hook or message from the hub does."
    anchor: "3-1-the-verbs-and-who-starts-them"
  - id: "R-2"
    kind: requirement
    text: "The machine's client secret is read from standard input alone and its signing key is made on the host; each is kept in a file of its own in the host directory, readable by its owner only, and neither, nor the token the secret is exchanged for, appears in an argument, an environment, an output, an error, a log, a record or a model session."
    anchor: "3-2-the-two-secrets"
  - id: "R-3"
    kind: requirement
    text: "Before a pass is asked for, the evidence is read with the reader's own rules of authors, acceptance and findings, and each row of section 3.3's table leaves the decision to the person, with its word."
    anchor: "3-3-what-is-left-to-the-person-before-a-pass-is-asked-for"
  - id: "R-4"
    kind: requirement
    text: "The answer is formed by a model session with the limits of a judge session, over the change taken from a local repository whose tree equals the registered one; it is `approve`, `request-changes` or `leave`, read from a closed form, and anything else is `leave`."
    anchor: "3-4-the-answer"
  - id: "R-5"
    kind: requirement
    text: "The act is asked for and signed only after the pass was renewed where needed and the revision, the policy and the evidence were read again and are unchanged, and only where every member of the bytes the cell returned equals what section 3.5 names; after a renewal the act is asked for anew."
    anchor: "3-5-the-act"
  - id: "R-6"
    kind: requirement
    text: "An act whose answer was lost is confirmed again, and a start never asks for a second act after it sent a signature; where the cell says that the act expired unrecorded, the next start may decide anew; where the cell cannot say what became of it, the result is `unknown`, and no later start on this host decides that revision until a person has looked."
    anchor: "3-6-a-lost-answer"
  - id: "R-7"
    kind: requirement
    text: "A start on a revision whose evidence and policy are what they were when it was left to the person ends at once with the recorded word, asks for no pass and starts no session."
    anchor: "3-7-what-is-recorded"
  - id: "R-8"
    kind: requirement
    text: "No release carries the verb before the platform's texts that section 3.9 names are in force and this product's reader counts a delegated decision."
    anchor: "3-9-before-a-release-carries-it"
---

# 224: The program that decides

## 1. Purpose

A person can grant a machine the right to decide a review for them. This product reads such a
decision (specs 170, 184, 218 and 219), and nothing in it makes one. Spec 154 leaves the
machine that decides to a later spec. This is that spec, for the command line's side.

The machine is a second look and not a shortcut. It acts only where an accepted candidate has
been judged without a finding, it uses a model to read the change once more, and it hands back
to the person whatever it cannot settle. The record names it, and it never appears as the
person.

Deciding is not delivering. A change that a delegated run wrote is delivered under spec 154
section 3.4, which this spec does not change.

## 2. Territory

The implementing change adds the verbs to `crates/statecraft-cli/` and declares its `extends`
edges there. This text declares none.

## 3. Behavior

### 3.1 The verbs and who starts them

| Verb | What it does |
|---|---|
| `delegate identity init --client <id>` | reads the client secret from standard input, makes the signing key, and prints the public half for the grant |
| `delegate identity show` | prints the client's id, the public key and whether both files are usable; never a secret |
| `delegate identity remove` | deletes both files of this host; it ends no grant, and says so and that the person revokes the grant to end it |
| `delegate decide --delegation <id> --revision <id>` | sections 3.3 to 3.7, for one revision |
| `delegate decide --delegation <id> --next` | the same, for one revision that this computer sent |

A person starts them, or a timer that person set up. The product sets up no timer, and no run,
loop, hook or message from the hub starts a decision.

**`--next` is for a timer, which knows no revision.** It asks the cell for no list. It takes the
candidates of this repository's delegated runs that the ledger of spec 123 section 3.7 holds as
registered at this cell and whose records the cell accepted, and looks at one of them:

1. It leaves out each one whose kept word (section 3.7) is `decided`, `not-waiting`, `unknown`,
   `revision-not-delegated`, `record-missing` or `delegate-scope-too-large`. None of them passes
   by itself. Named with `--revision`, such a one is read again, but for `unknown`.
2. Of the others it takes the first it has never looked at, in the order they were sent. With none,
   it takes the one it looked at longest ago, since new evidence may have come in.
3. With nothing left it ends `nothing-waiting`, exit 0, and sends no request.

So one that was left to the person never holds up those behind it, and a start reads one review at
most. A computer that did not send the records finds nothing and is given the revision.

**How often a timer can start it.** The cell answers a machine's reads 30 times an hour for each
grant, and a start that decides reads twice. Every five minutes stays well inside that.

Before anything is sent, `decide` checks that no halt is in force, that both secrets are usable
(section 3.2), and that the host holds a signing key. A failure is a refusal, exit 2.

One `decide` runs at a time on a host. Each takes an exclusive lock on a file of its own in
`~/.statecraft-host/delegate/` and holds it until it ends. The lock belongs to the open file, so it
ends with the process, however that ends. A second one is refused `decide-in-progress`, and one that
cannot take the lock for another reason is refused too. This keeps the product's own starts apart. It
holds back no program that ignores the lock and no other computer (section 3.6).

### 3.2 The two secrets

| Secret | Where |
|---|---|
| The client secret, which signs the machine in | `~/.statecraft-host/delegate/<client>.secret` |
| The signing key, which signs its acts | `~/.statecraft-host/delegate/<client>.seed` |
| The token the secret is exchanged for | memory of the one process, for that process |

- Both files follow spec 127 section 3.2: exclusive creation, mode `0600` in a directory of
  mode `0700`, and a link, another kind of file or one that others can read is never used.
- The signing key is never the host's key, and a grant that names the host's key is refused
  `delegate-key-is-host-key`.
- The machine signs in as itself for each pass and each renewal. No person's sign-in is read,
  sent or needed.
- The model session gets a built-up environment without either, and its boundary closes the
  host directory, as spec 127 has it for every session.

**What this does not stop.** Whoever controls the whole computer has both secrets and the host
key, and can decide as that machine until the person revokes the grant or it ends. A program
that runs as the same system user can read both files. The daily limit in the policy bounds
what either can do.

### 3.3 What is left to the person before a pass is asked for

`decide` reads from the cell, in one answer and without a pass: the registration, the decisions, the
original records of the acceptances, the judges, the attempts and their signatures, the policy in
force, and the admission policy the revision is judged by. It checks the signatures and applies specs 170, 219 and 222 to them with the same code the bundle reader
uses. A pass is the cell's Execution block for one attempt (spec 154).

| What it finds | The word |
|---|---|
| The policy does not name this delegate for `review.decide` here, or the cell refuses the read for that reason | `not-delegated` |
| The policy in force or the admission policy the revision was registered under marks the kind critical | `critical-kind` |
| The policy's daily limit leaves this machine no decision now | `delegate-cap-reached` |
| The revision was registered without a delegation, so no machine can decide it | `revision-not-delegated` |
| No acceptance in force reads `accepted` for the registered tree | `no-acceptance` |
| No judge in another session with `no-findings` | `no-judge` |
| A finding about the content, whatever acceptance it names | `judge-findings` |
| An author whose host or session the records do not show | `author-unknown` |
| A run record in the answer is erased or does not read | `record-erased` |
| The cell refuses the read because a record is gone that nobody erased | `record-missing` |
| The decision is no longer open, or this delegate has decided this revision already | `not-waiting` |

Each leaves the decision to the person and costs no pass. `critical-kind` is left to the person
because this product has no judge that runs on another computer than the one that wrote the
change, and such a kind asks for one. `delegate-cap-reached` is said of the machine and not of the
revision, so it is not kept as the revision's word, and the next start reads anew.

What one `decide` checked says nothing about what the cell or a reader will count. Each of them
applies its own rules to its own record.

### 3.4 The answer

With none of those, `decide` asks for a pass for a new run and attempt and records the attempt
before the session starts (spec 154 section 3.1). The request carries the machine's own token
in place of a person's, and the host's signature. It names the spec the revision was registered
under, since the cell compares the two, and a run id of spec 154 section 3.11's form with that
spec. Its one operation is `review.decide`. A run that decides builds nothing, holds no lease on
the spec and waits for none.

**The change** is read from a repository on this computer: the registered commit's tree must
equal the registered tree, format included, and its base is the registered base. Otherwise the
word is `content-not-here`. The cell holds no code and is asked for none.

**The session** has every limit of spec 082 section 3.3's table and that section's way to give
inputs: the frame, the spec's text at the base, the diff, and here also the acceptance and the
judges' verdicts. It never sees the act, the token or a key. Spec 116's corpus of hostile input
is extended to it.

**The form** is the last fenced JSON block of the final message:

```json
{ "answer": "approve", "reason": "one line" }
```

| Answer | What follows |
|---|---|
| `approve` or `request-changes` | section 3.5 |
| `leave` | the person decides; the word is `model-left-it` |
| no block, another word, an extra member, no reason, a deadline, a refusal the supervisor counted | the same, `no-answer` |

The reason is at most 500 bytes of one line. It is the model's text about a change that may be
hostile. It is shown as the model's and never read for a rule. A reason with a control character, a
terminal sequence or a character that changes the direction of text makes the answer `no-answer`, so
none reaches a terminal, the desk or a record.

### 3.5 The act

In this order:

1. **Renew.** Where the pass has ended or is about to, one renewal is asked for (spec 217). An act is
   bound to the pass it was asked for under, so a renewal never comes after step 3.
2. **Read again.** Any change of the registration, the policy or the evidence drops the answer:
   `moved`. The next start reads anew. Where the pass names a run and attempt that wrote this
   content, the decision is left to the person, `own-work`. A pass is for a new run, so this does
   not arise from this product; it keeps a wrong pass from being used to approve its own work.
3. **Ask.** The cell returns the act's exact bytes. Each of these must equal what was asked for or
   read: the kind, the cell, the tenant, the repository and the revision; the decision and its note;
   the acting machine and the digest of the presented chain; the policy, with the repository's
   override where there is one; the basis, the submission and the cited records that step 2 read;
   and an end 120 seconds after its start. No member may be unknown. Otherwise nothing is signed:
   `act-mismatch`, exit 2.
4. **Sign and confirm.** The machine's key signs those bytes under `statecraft.delegate-act`, and the
   signature goes to the address the platform has for a machine's confirmation.

The note is the answer's reason. So the person reads at the decision why the machine made it.

The act says that the delegate decided, under whose grant. Nothing in it or in this product's
output says that the person did.

### 3.6 A lost answer

Where the answer to a confirmation is lost, the same act is confirmed again, once at a time. An act
lives 120 seconds. A start that has sent a signature asks for no second act.

| What the cell says | The result |
|---|---|
| it recorded it, now or before | `decided`, with the record's id |
| it refused it | `refused`, with the cell's word |
| the act ended unrecorded, `act-expired`, or the cell failed before it wrote anything | `refused`, with that word. Nothing was recorded, so it is not kept as the revision's word, and the next start may decide anew |
| it cannot say, also when asked once more after a few seconds | `unknown` |
| the pass has ended or the grant is revoked, which says nothing about the act; or no answer comes at all | `unknown` |

`unknown` is shown as that word and never as "not recorded". Every later `decide` on that
revision ends `unknown` until a person has run `delegate decide --revision <id> --looked`,
which records that they looked, and decides nothing. It takes the word `unknown` away, so the next
start, `--next` included, reads the revision anew and ends `not-waiting` where the cell shows the
decision. Without a terminal `--looked` is refused, `needs-a-person`, so that no timer gives it.

**Another computer with the same machine identity** does not know of an `unknown` kept here. What keeps
it from deciding again is this product's own check, section 3.3's `not-waiting`, where the cell
shows the decision, and whatever the cell refuses by its own rules. Where it refuses an act because
this delegate has decided the revision, `not-waiting` is kept here too. Where the policy asks for
distinct approvers, two decisions under one person's grant count once (spec 184 section 3.2).

### 3.7 What is recorded

The host keeps for each revision, in the product home: a digest of the evidence and the policy it
read, the word, the time, and, where there was one, the pass's digest, the act's id, the answer
and its reason. The record holds no secret and no record's content.

- **The next start** compares the revision and that digest. Where both are the same, it ends with
  the recorded word. New evidence or another policy makes it read anew.
- **At the desk** a revision that was left to the person is listed among what waits for them, with
  the word. At the cell it stays undecided, as it was.

### 3.8 When something ends

| What ends | What `decide` does |
|---|---|
| The grant is revoked or has ended | stops at once, signs nothing and asks for nothing more under it |
| The daily limit is reached at the ask or the confirmation, since another act took the last place | ends with the cell's word; the next start reads how many are left |
| The grant has no run left, `delegation-used-up` | ends with that word and asks for no pass under that grant again; the person makes a new grant |
| The cell answers that it was asked too often, `rate-limited` | ends with that word, exit 2. It says nothing about the revision, so it is not kept as its word, and the next start asks again |
| The cell answers a read that it cannot serve it now, `store-unavailable`, before an act was confirmed | the read is sent once more after a few seconds; where the answer is the same, `decide` ends with that word, exit 2. It says nothing about the revision, so it is not kept as its word, and the next start asks again |
| The cell answers that the record to be read is over its limit, `delegate-scope-too-large` | the decision is left to the person, and that word is kept. New evidence does not lift it |
| The cell does not answer, before an act was confirmed | ends `hub-required`, exit 2; nothing is decided offline |
| A halt comes into force while it runs | the session is ended and nothing is signed |

`decided` is exit 0. A decision left to the person, and `unknown`, are exit 1. A refusal is exit 2, and
so are `moved` and every row of this table but `delegate-scope-too-large`, which is left to the person.

### 3.9 Before a release carries it

Each of these is the platform's, and no release carries `delegate decide` before all are in
force: the pass for a machine that decides, the one route it reads a review by, the address of
its confirmation, and the cell's own check of authors and findings (spec 219 section 3.3). The
names of the routes and of their members are the platform's texts'. The build takes them from
there and from vectors both sides hold.

The hold of spec 179 section 3.2, with the conditions specs 219 and 222 add to it, stands apart
from this one: until it is lifted, a reader counts no delegated decision, whoever made it.

### 3.10 The amended specs

- **006**: the verbs of section 3.1, their words and their exit codes.
- **116** section 3.4: the corpus of hostile input also covers the session of section 3.4 here.
- **154** section 3.1: a pass may also be asked for to decide. That request carries the machine's
  own token, names the spec the revision was registered under and builds nothing of it, holds no
  lease, and launches the session of section 3.4, not
  an attempt that writes. Every rule there for a run that writes is unchanged.

## 4. Out of scope

- A judge on another computer than the one that wrote the change, and so every critical kind.
- A delegated act on a pull request (specs 172 and 223). The machine decides reviews at the cell.
- A system user of its own for the machine's files.
- A start from the hub or from a phone.
- A list of waiting reviews from the cell.
- Who sends a run's records, which is spec 225.

## 5. Resolved decisions

**2027-01-02 (owner): a model session forms the answer.** A rule that approves whatever was
accepted and has no finding would add no second look. Cost: tokens for each decision, and a
model can be wrong. The record shows each decision as the machine's.

**2027-01-02 (owner): the machine may ask for changes.** A machine that can only approve hands
every bad change to the person. Cost: a wrong answer holds a change up until the
person decides.

**2027-01-02 (owner): any enrolled computer may decide,** the one that wrote the change included.
A person with one computer can then use it. Cost: on that computer, one break-in reaches the
change, its judge and the decision. On another one, the machine needs read access to the
repository.

**2027-01-02 (owner): a person or their own timer starts it.** A start from the hub would be a new
kind of remote start to secure. Cost: nothing happens until somebody sets a timer up.

**2027-01-02 (owner): no system user of its own at first.** Cost: section 3.2 says who can then
read the secrets.

**2027-01-02 (owner): critical kinds stay with the person** in the first version. Cost: the person
decides them all.

**2027-01-02 (owner): the machine signs in as itself, at each pass and each renewal,** and the grant
lasts up to 30 days. The person has named the machine and its key in the grant. Cost: whoever
takes over the whole computer can decide until the grant is revoked or ends.

**2027-01-02 (owner): the same machine does not decide the same revision twice,** also when new
evidence has come in. Otherwise whoever can send evidence could have it asked again until the answer
is another one. Cost: after a wrong answer only a person can decide that revision again; a new
revision starts afresh.

**2027-01-02 (owner): the cell's limits for a machine** are 30 reads an hour for each grant, 32 MiB
for what one read returns, and 1,000 decisions or tries for each grant. Cost: no real review was
measured against the 32 MiB, and one above it is left to the person; who needs more than 1,000
makes a new grant earlier.

**2027-01-02 (drafting): one revision for each start.** A start that works through a list would go on
after its first mistake. Cost: a timer runs more often.

**2027-01-02 (drafting): `--next` looks at what this computer sent.** That needs nothing new from the
cell and gives the machine nothing more to read. Cost: a second computer that only decides has to
be given each revision, until a later text has the cell list what waits.

**2027-01-02 (drafting): `unknown` needs a person.** A new act after an unknown one could record two
decisions. Cost: a revision waits until somebody has looked.

**2027-01-02 (drafting): the reason goes into the act as its note.** Who reads the decision later
should see why the machine made it. Cost: a model's text stands in a record that is kept.

**2027-01-02 (drafting): an unreadable answer is `leave`.** An answer that is read generously can be
written by the change it is about. Cost: a model that gets the form wrong costs a pass and decides
nothing.

**2027-01-02 (implementation): what a client id may be.** 2 to 128 characters: lower case letters,
digits, `.`, `_` and `-`, the first a letter or a digit. The id names two files, and ids that differ
in case alone would be one file on many computers. Cost: a client with another id is registered
again under one that fits.

**2027-01-02 (implementation): one identity on a host.** `show` and `remove` name no client, so
`init` is refused while the host holds a file of any. Cost: a host that decides under two machines'
names is not possible.

**2027-01-02 (implementation): the identity verbs come before the verb that decides.** Only
`delegate decide` waits for section 3.9. The person needs the public key for the grant. Each answer
says that the key decides nothing yet. Cost: a secret may lie on a host before anything uses it.

## 6. Open for the owner

Nothing.

## Verification

The tests are written by the implementing change, against a scripted cell and with throwaway keys.
It is split into secrets, pass, session and act.

```verify:cli
cargo test -p statecraft-cli --locked --test delegate_identity
cargo test -p statecraft-cli --locked --test delegate_decide
```
