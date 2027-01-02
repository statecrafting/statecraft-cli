//! What `hosted submit-records` sends, and what it never sends (spec 123).
//!
//! This module is the selection and the encoding, and it speaks to nothing:
//! no network, no product home, no clock. Given a chain's verified records,
//! the chain file's bytes, the hashes the local ledger records as accepted
//! and the known secret values and local path prefixes, it answers which
//! records are submitted against which revision, which are withheld and why,
//! and the exact bytes of the segment. The verb in `hosted.rs` binds it to
//! the cell.
//!
//! Three properties, each the spec's:
//!
//! - **Exact bytes or nothing** (section 3.4). A record is submitted as the
//!   chain line without its newline, or withheld whole. Nothing here alters,
//!   redacts or serializes a record again.
//! - **A closed allowlist** (section 3.3). [`admitted`] is a table in the
//!   binary and no option widens it.
//! - **The local reason stays local.** A [`Reason`] is for the operator's
//!   plan and answer. The segment carries only `submitted` or `withheld`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use statecraft_envelope::hash::sha256_hex;
use statecraft_envelope::host::{HOST_SIGNATURE_EVIDENCE_TYPE, HostDomain, HostSignatureLine};
use statecraft_envelope::reference::{Construction, GitOid, GitSubject, ProducerDigest, Reference};
use statecraft_run::record::{Chain, Entry, Kind};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The evidence type of one submitted record (section 3.5).
pub const RECORD_TYPE: &str = "statecraft-cli/run-record";
/// The evidence type of the segment (section 3.5).
pub const SEGMENT_TYPE: &str = "statecraft-cli/run-record-segment";
/// `schema_version` of both: this spec's line format (section 5).
pub const SCHEMA_VERSION: &str = "1";
/// The canonicalization the record hash was computed under.
pub const CANONICALIZATION: &str = "attest-ledger-link/0.2.0";
/// The prefix a record hash carries in the chain.
pub const RECORD_HASH_PREFIX: &str = "sha256:";
/// A known secret shorter than this is not searched for (section 3.4 rule 1).
pub const SECRET_MINIMUM: usize = 8;
/// What detection does not cover, stated on every invocation (section 3.4).
pub const RESIDUAL: &str = "withholding is by known secret value and known local path prefix: \
     a secret this product was not told about, and a path under no known prefix, are not detected";

/// Why a record is not submitted. Reported locally and never sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// Its subject and kind are not in section 3.3's table.
    Subject,
    /// `--withhold-operator-text`, and it carries operator-typed text.
    OperatorText,
    /// Spec 168 I-2: a local account label cannot leave the host.
    AccountLabel,
    /// Its line holds a known secret value (section 3.4 rule 1).
    SecretValue,
    /// Its line holds a known local path prefix (section 3.4 rule 2).
    LocalPath,
    /// No revision can be named for it, or its commit is not an object in
    /// the repository (section 3.5 rule 3).
    NoRevision,
    /// The chain file's line no longer equals the record the reader verified
    /// at that position (section 3.2 item 2).
    LineChanged,
    /// It is of a run started under a delegation, and `--run` names none
    /// (spec 154 section 3.7).
    DelegatedRun,
    /// It is an attempt's own record, and the attempt's revision is not
    /// registered yet (spec 154 section 3.7).
    CandidateNotRegistered,
    /// No request under a chain can carry it (spec 154 section 3.7).
    BodyTooLarge,
}

impl Reason {
    /// The local reason word.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Reason::Subject => "subject",
            Reason::OperatorText => "operator-text",
            Reason::AccountLabel => "account-label",
            Reason::SecretValue => "secret-value",
            Reason::LocalPath => "local-path",
            Reason::NoRevision => "no-revision",
            Reason::LineChanged => "line-changed",
            Reason::DelegatedRun => "delegated-run",
            Reason::CandidateNotRegistered => "candidate-not-registered",
            Reason::BodyTooLarge => "body-too-large",
        }
    }
}

/// Section 3.3's table: whether a record of this subject and kind is a
/// candidate for submission. Closed: every other pair is withheld.
#[must_use]
pub fn admitted(subject: &str, kind: Kind) -> bool {
    match subject {
        // The attempt's intent is the `prepare-workspace` intent.
        "prepare-workspace" => matches!(kind, Kind::Intent | Kind::Outcome | Kind::Reconciliation),
        "attempt" => matches!(kind, Kind::Outcome | Kind::Reconciliation),
        // Spec 216 section 3.3: the attempt's own record of its session.
        crate::launch::SESSION_SUBJECT => kind == Kind::Evidence,
        "acceptance" | "review-verdict" | "review-decision" | "delivery" | "delivery-result"
        | "question-answer" => kind == Kind::Evidence,
        _ => false,
    }
}

/// Section 3.5 rule 1: the subjects whose record is submitted against the
/// candidate it names.
#[must_use]
pub fn candidate_subject(subject: &str) -> bool {
    matches!(
        subject,
        "acceptance" | "review-verdict" | "review-decision" | "delivery" | "delivery-result"
    )
}

/// Whether a record carries operator-typed text (section 3.3's last
/// column): every `question-answer`, and a `review-decision` whose decider
/// is an operator.
#[must_use]
pub fn operator_text(entry: &Entry) -> bool {
    match entry.subject.as_str() {
        "question-answer" => true,
        "review-decision" => entry.detail["by"]["kind"] == "operator",
        _ => false,
    }
}

/// The known secret values and local path prefixes of section 3.4. The
/// secrets are borrowed for the length of the scan and never copied out.
pub struct Known<'a> {
    secrets: Vec<&'a str>,
    prefixes: Vec<String>,
    repository: Vec<String>,
}

/// A path in its given and its canonical spelling, without a trailing
/// separator. A spelling that is empty or the filesystem root names no
/// prefix and is dropped.
fn spellings(path: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in [Some(path.to_path_buf()), path.canonicalize().ok()]
        .into_iter()
        .flatten()
    {
        let s = p.to_string_lossy().trim_end_matches('/').to_string();
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// A needle as it stands in a JSON string, when that differs from the value.
fn escaped(value: &str) -> Option<String> {
    let quoted = serde_json::to_string(value).ok()?;
    let inner = &quoted[1..quoted.len() - 1];
    (inner != value).then(|| inner.to_string())
}

fn occurrences(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return Vec::new();
    }
    (0..=hay.len() - needle.len())
        .filter(|&i| &hay[i..i + needle.len()] == needle)
        .collect()
}

impl<'a> Known<'a> {
    /// `secrets` shorter than [`SECRET_MINIMUM`] bytes are not searched for.
    /// `prefixes` are the product home, the user's home directory and the
    /// system temporary directory; `repository` is the registered root.
    /// Each path is known in its given and canonical spelling.
    #[must_use]
    pub fn new(
        secrets: impl IntoIterator<Item = &'a str>,
        prefixes: &[&Path],
        repository: &Path,
    ) -> Self {
        let repository = spellings(repository);
        let mut all = repository.clone();
        for p in prefixes {
            for s in spellings(p) {
                if !all.contains(&s) {
                    all.push(s);
                }
            }
        }
        Known {
            secrets: secrets
                .into_iter()
                .filter(|s| s.len() >= SECRET_MINIMUM)
                .collect(),
            prefixes: all,
            repository,
        }
    }

    /// How many secret values are searched for.
    #[must_use]
    pub fn secrets(&self) -> usize {
        self.secrets.len()
    }

    /// Every known prefix spelling. A path, never a secret.
    #[must_use]
    pub fn prefixes(&self) -> &[String] {
        &self.prefixes
    }

    /// Section 3.4: why this line is withheld whole, if it is.
    ///
    /// A secret value anywhere in the line withholds it. So does every
    /// occurrence of a known prefix, except that with
    /// `include_repository_paths` an occurrence lying inside an occurrence
    /// of the registered repository's root is allowed: the path it begins
    /// is the repository's. Both the value and its spelling inside a JSON
    /// string are searched for.
    #[must_use]
    pub fn withholds(&self, line: &[u8], include_repository_paths: bool) -> Option<Reason> {
        for secret in &self.secrets {
            // The escaped copy of a secret is zeroed when it is dropped.
            let spelled = zeroize::Zeroizing::new(escaped(secret).unwrap_or_default());
            if !occurrences(line, secret.as_bytes()).is_empty()
                || !occurrences(line, spelled.as_bytes()).is_empty()
            {
                return Some(Reason::SecretValue);
            }
        }
        let spans = |needles: &[String]| -> Vec<(usize, usize)> {
            needles
                .iter()
                .flat_map(|n| std::iter::once(n.clone()).chain(escaped(n)))
                .flat_map(|n| {
                    occurrences(line, n.as_bytes())
                        .into_iter()
                        .map(move |at| (at, at + n.len()))
                })
                .collect()
        };
        let allowed = if include_repository_paths {
            spans(&self.repository)
        } else {
            Vec::new()
        };
        spans(&self.prefixes)
            .into_iter()
            .any(|(start, end)| !allowed.iter().any(|&(s, e)| s <= start && end <= e))
            .then_some(Reason::LocalPath)
    }
}

/// One verified record of the chain, as the selection reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    /// Its `record_hash`, with the `sha256:` prefix as stored.
    pub hash: String,
    /// The record as the reader holds it, for the comparison of section 3.2
    /// item 2.
    pub whole: Value,
    /// Its payload decoded, when it decodes as spec 003's `Entry`.
    pub entry: Option<Entry>,
}

/// Every complete record the reader verified, oldest first.
#[must_use]
pub fn stored(chain: &Chain) -> Vec<Stored> {
    chain
        .records()
        .iter()
        .map(|r| Stored {
            hash: r.record_hash.clone(),
            whole: serde_json::to_value(r).unwrap_or(Value::Null),
            entry: serde_json::from_value(r.payload.clone()).ok(),
        })
        .collect()
}

/// The chain file's lines for `records`, each without its newline (section
/// 3.2 item 2). A line is given only when it parses to exactly the record
/// the reader verified at the same position; a trailing line without its
/// newline is a torn tail and is never read.
#[must_use]
pub fn lines<'a>(file: &'a [u8], records: &[Stored]) -> Vec<Option<&'a [u8]>> {
    let mut complete = file
        .split_inclusive(|b| *b == b'\n')
        .filter_map(|l| l.strip_suffix(b"\n"))
        .filter(|l| !l.is_empty());
    records
        .iter()
        .map(|r| {
            let line = complete.next()?;
            let parsed: Value = serde_json::from_slice(line).ok()?;
            (parsed == r.whole).then_some(line)
        })
        .collect()
}

/// The revision a record is submitted against, before it is registered.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Target {
    /// The commit: a candidate, or an attempt's base.
    pub commit: String,
    /// The attempt's base, when `commit` is a candidate (section 3.5 rule 1).
    pub base: Option<String>,
}

/// Whether a commit is an object in the repository, and its tree.
pub trait Objects {
    /// The tree of `commit`, or `None` when it is not a commit there.
    fn tree(&self, commit: &str) -> Option<String>;
}

/// A lowercase hexadecimal object id of either object format. Anything else
/// names no object and is never handed to Git.
#[must_use]
pub fn is_object_id(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn text<'v>(v: &'v Value, key: &str) -> Option<&'v str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Section 3.5 rules 1 and 2 for every record of the chain: the revision
/// each would be submitted against, or `None` where none can be named
/// (rule 3). Nothing here asks whether the commit exists.
#[must_use]
pub fn targets(records: &[Stored]) -> Vec<Option<Target>> {
    // An attempt's base: the `baseCommit` of its `prepare-workspace` intent.
    let mut bases: BTreeMap<(&str, u32), &str> = BTreeMap::new();
    // A delivery's candidate, by the delivery record's identity.
    let mut deliveries: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    for e in records.iter().filter_map(|r| r.entry.as_ref()) {
        if e.kind == Kind::Intent
            && e.subject == "prepare-workspace"
            && let Some(base) = text(&e.detail, "baseCommit")
        {
            bases.entry((e.run_id.as_str(), e.attempt)).or_insert(base);
        }
        if e.subject == "delivery"
            && let (Some(id), Some(candidate)) =
                (text(&e.detail, "id"), text(&e.detail, "candidate"))
        {
            deliveries.insert((e.run_id.as_str(), id), candidate);
        }
    }
    records
        .iter()
        .map(|r| {
            let e = r.entry.as_ref()?;
            let base = *bases.get(&(e.run_id.as_str(), e.attempt))?;
            let candidate = match e.subject.as_str() {
                "delivery-result" => text(&e.detail, "delivery")
                    .and_then(|id| deliveries.get(&(e.run_id.as_str(), id)).copied()),
                s if candidate_subject(s) => text(&e.detail, "candidate"),
                _ => None,
            };
            Some(match candidate {
                Some(c) => Target {
                    commit: c.to_string(),
                    base: Some(base.to_string()),
                },
                None => Target {
                    commit: base.to_string(),
                    base: None,
                },
            })
        })
        .collect()
}

/// What the operator chose (section 3.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// `--run`: only this run's records are considered.
    pub run: Option<String>,
    /// `--include-repository-paths` (section 3.4 rule 2).
    pub include_repository_paths: bool,
    /// `--withhold-operator-text` (section 3.3).
    pub withhold_operator_text: bool,
    /// The runs started under a delegation, when `--run` names none.
    pub unnamed: BTreeSet<String>,
    /// For a named delegated run: its attempts, and whether each one's own
    /// records wait for its revision. Each group is then one attempt's.
    pub attempts: Option<BTreeMap<u32, bool>>,
}

/// One record this invocation submits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submit {
    /// Its position in the chain.
    pub position: usize,
    /// Its record hash, as stored.
    pub hash: String,
    /// Its subject.
    pub subject: String,
    /// Its run.
    pub run: String,
    /// Its attempt.
    pub attempt: u32,
    /// The exact line bytes, without the newline.
    pub line: Vec<u8>,
    /// Whether it carries operator-typed text.
    pub operator_text: bool,
    /// The work order's `host`, when the record is an intent carrying one
    /// (section 3.4: sent when its record is, and named in the plan).
    pub host: Option<String>,
    /// Each matching `host.run-record` signature line, without its newline
    /// (section 3.5, host signatures, rule 1).
    pub signatures: Vec<Vec<u8>>,
}

/// One record this invocation withholds, and the local reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withheld {
    /// Its position in the chain.
    pub position: usize,
    /// Its record hash, as stored.
    pub hash: String,
    /// Why. Never sent.
    pub reason: Reason,
}

/// The records submitted against one revision, in chain order (section 3.6
/// rule 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// The revision.
    pub target: Target,
    /// The one attempt the records are of, in a delegated run.
    pub attempt: Option<u32>,
    /// The commit's tree.
    pub tree: String,
    /// Its records.
    pub records: Vec<Submit>,
}

/// What one invocation would do, as a function of its inputs (section 3.1
/// item 3).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    /// The groups, ordered by the chain position of their first record.
    pub groups: Vec<Group>,
    /// Every considered record that is not submitted.
    pub withheld: Vec<Withheld>,
    /// The segment's exact bytes, when anything is submitted.
    pub segment: Option<Vec<u8>>,
}

impl Plan {
    /// How many records are submitted.
    #[must_use]
    pub fn submitted(&self) -> usize {
        self.groups.iter().map(|g| g.records.len()).sum()
    }

    /// The count withheld under each local reason word.
    #[must_use]
    pub fn withheld_counts(&self) -> BTreeMap<&'static str, usize> {
        let mut counts = BTreeMap::new();
        for w in &self.withheld {
            *counts.entry(w.reason.word()).or_insert(0) += 1;
        }
        counts
    }
}

/// The signature lines of a chain's signature file that match each record
/// (section 3.5, host signatures, rule 1): well formed, under
/// `host.run-record`, naming the record's hash, and whose `payload_digest`
/// is SHA-256 over the record's line bytes. Several matching lines are each
/// given. A line that matches nothing is ignored and is never an error.
fn signatures_for<'s>(file: &'s [u8], hash: &str, line: &[u8]) -> Vec<&'s [u8]> {
    let digest = sha256_hex(line);
    file.split_inclusive(|b| *b == b'\n')
        .filter_map(|l| l.strip_suffix(b"\n"))
        .filter(|l| {
            matches!(
                HostSignatureLine::parse(l),
                Ok(HostSignatureLine {
                    domain: HostDomain::RunRecord,
                    record_hash: Some(h),
                    payload_digest,
                    ..
                }) if h == hash && hex::encode(payload_digest) == digest
            )
        })
        .collect()
}

/// Whether a record names a provider account by a label other than `default`
/// (spec 178 section 3.2), wherever in the record it stands: an intent holds
/// its placement, an object with a `label`, and its work order holds the pin,
/// a string. A label of any other form is read as one that names an account.
fn names_account(value: &Value) -> bool {
    match value {
        Value::Object(members) => members.iter().any(|(key, member)| {
            if key != "providerAccount" {
                return names_account(member);
            }
            match member {
                Value::Null => false,
                Value::Object(account) => {
                    account.get("label").is_some_and(|label| label != "default")
                }
                label => label != "default",
            }
        }),
        Value::Array(items) => items.iter().any(names_account),
        _ => false,
    }
}

/// Everything the selection reads.
pub struct Inputs<'a> {
    /// The chain's verified records, oldest first.
    pub records: &'a [Stored],
    /// The chain file's bytes, read once.
    pub file: &'a [u8],
    /// The chain's signature file's bytes; empty when there is none.
    pub signatures: &'a [u8],
    /// The record hashes the local ledger records as accepted by this cell.
    pub accepted: &'a BTreeSet<String>,
}

/// Select and group (sections 3.1 to 3.6). Pure: the same inputs give the
/// same plan, and nothing is read or written.
#[must_use]
pub fn plan(
    inputs: &Inputs<'_>,
    options: &Options,
    known: &Known<'_>,
    objects: &dyn Objects,
) -> Plan {
    let lines = lines(inputs.file, inputs.records);
    let targets = targets(inputs.records);
    let exists = |commit: &str| -> Option<String> {
        is_object_id(commit).then(|| objects.tree(commit)).flatten()
    };
    let mut plan = Plan::default();
    for (position, record) in inputs.records.iter().enumerate() {
        // Section 3.1 item 2: what the ledger records as accepted by this
        // cell is not considered again, and `--run` narrows to one run.
        if inputs.accepted.contains(&record.hash) {
            continue;
        }
        if let Some(run) = &options.run
            && record.entry.as_ref().map(|e| e.run_id.as_str()) != Some(run.as_str())
        {
            continue;
        }
        let mut withhold = |reason| {
            plan.withheld.push(Withheld {
                position,
                hash: record.hash.clone(),
                reason,
            });
        };
        if let Some(entry) = &record.entry
            && options.unnamed.contains(&entry.run_id)
        {
            withhold(Reason::DelegatedRun);
            continue;
        }
        let Some(entry) = record
            .entry
            .as_ref()
            .filter(|e| admitted(&e.subject, e.kind))
        else {
            withhold(Reason::Subject);
            continue;
        };
        if options.withhold_operator_text && operator_text(entry) {
            withhold(Reason::OperatorText);
            continue;
        }
        if names_account(&entry.detail) {
            withhold(Reason::AccountLabel);
            continue;
        }
        let Some(line) = lines[position] else {
            withhold(Reason::LineChanged);
            continue;
        };
        if let Some(reason) = known.withholds(line, options.include_repository_paths) {
            withhold(reason);
            continue;
        }
        // Section 3.5 rule 3: the revision must be nameable, and the commit
        // (and a candidate's base) an object in the repository.
        let named = targets[position].clone().and_then(|t| {
            let tree = exists(&t.commit)?;
            match &t.base {
                Some(base) => exists(base).map(|_| (t, tree)),
                None => Some((t, tree)),
            }
        });
        let Some((target, tree)) = named else {
            withhold(Reason::NoRevision);
            continue;
        };
        let submit = Submit {
            position,
            hash: record.hash.clone(),
            subject: entry.subject.clone(),
            run: entry.run_id.clone(),
            attempt: entry.attempt,
            line: line.to_vec(),
            operator_text: operator_text(entry),
            host: text(&entry.detail["workOrder"], "host").map(str::to_string),
            signatures: signatures_for(inputs.signatures, &record.hash, line)
                .into_iter()
                .map(<[u8]>::to_vec)
                .collect(),
        };
        // Groups keep the order of their first record (section 3.6 rule 1).
        let attempt = options.attempts.as_ref().map(|_| entry.attempt);
        let same = |g: &&mut Group| g.target == target && g.attempt == attempt;
        match plan.groups.iter_mut().find(same) {
            Some(group) => group.records.push(submit),
            None => plan.groups.push(Group {
                target,
                attempt,
                tree,
                records: vec![submit],
            }),
        }
    }
    if let Some(attempts) = &options.attempts {
        hold_own_records(&mut plan, attempts);
    }
    plan.segment = segment(inputs.records, &plan, inputs.accepted);
    plan
}

/// Spec 154 section 3.7, "The revision first": an attempt's own records, which
/// are against its base, stay here while its revision is not registered. A
/// plan that submits to the revision registers it first.
fn hold_own_records(plan: &mut Plan, waits: &BTreeMap<u32, bool>) {
    let registers: BTreeSet<u32> = plan
        .groups
        .iter()
        .filter(|g| g.target.base.is_some())
        .filter_map(|g| g.attempt)
        .collect();
    let held = |g: &Group| {
        g.target.base.is_none()
            && g.attempt
                .is_some_and(|n| waits.get(&n) != Some(&false) && !registers.contains(&n))
    };
    let (held, sent) = std::mem::take(&mut plan.groups).into_iter().partition(held);
    plan.groups = sent;
    let held: Vec<Group> = held;
    plan.withheld
        .extend(held.into_iter().flat_map(|g| g.records).map(|r| Withheld {
            position: r.position,
            hash: r.hash,
            reason: Reason::CandidateNotRegistered,
        }));
    plan.withheld.sort_by_key(|w| w.position);
}

/// How large a submission's request is, for [`fit`].
pub struct Sizes<'a> {
    /// The most bytes of a request under a chain.
    pub most: usize,
    /// The spec each attempt that sends under a chain names.
    pub chained: BTreeMap<u32, String>,
    /// The repository's id.
    pub repository: &'a str,
    /// The `origin` remote.
    pub origin: &'a str,
    /// The object format.
    pub format: &'a str,
    /// The segment's signature line, when this host signs one.
    pub sign: &'a dyn Fn(&[u8]) -> Option<Vec<u8>>,
}

impl Sizes<'_> {
    /// The request's bytes. Every `RevisionId` is as long as this one.
    fn of(&self, group: &Group, spec: &str, segment: Option<(&[u8], Option<&[u8]>)>) -> usize {
        let revision = "0".repeat(64);
        let (field, artifacts) = submission(
            self.repository,
            &revision,
            self.origin,
            self.format,
            group,
            segment,
            Some(spec),
        );
        statecraft_hosted::api::multipart(&field, &artifacts)
            .1
            .len()
    }
}

/// Split each group that goes under a chain into parts whose requests the cell
/// reads whole, between records. A record no request can carry is withheld.
///
/// The segment goes last, with the last part that has a record it fits beside.
/// Where the whole part does not fit with it, its smallest record carries the
/// segment alone. So that a part that failed is the same request when the verb
/// is run again, this is decided with the segment of the whole run, and not of
/// what is left of it. Three things still differ then: the part that carries
/// the segment, which is shorter by then; the parts of a group whose segment
/// went with one from its middle; and the parts divided where only the segment
/// of what is left fits. The cell keeps one attestation of a record however
/// often it comes (spec 123 section 3.6 rule 4). `records` are the chain's
/// hashes, as [`plan`] read them.
///
/// # Errors
///
/// The segment's length, when no record fits beside it: nothing can be sent.
pub fn fit(
    plan: &mut Plan,
    records: &[Stored],
    accepted: &BTreeSet<String>,
    attempts: &BTreeMap<u32, bool>,
    sizes: &Sizes<'_>,
) -> Result<(), usize> {
    let spec_of = |g: &Group| g.attempt.and_then(|n| sizes.chained.get(&n));
    // What each record adds to a request, by position; one byte is the comma
    // before its reference.
    let mut costs: BTreeMap<usize, usize> = BTreeMap::new();
    let of = |g: &Group, records: Vec<Submit>| Group {
        target: g.target.clone(),
        attempt: g.attempt,
        tree: g.tree.clone(),
        records,
    };
    for group in &mut plan.groups {
        let Some(spec) = spec_of(group) else { continue };
        let mut one = of(group, Vec::new());
        let bare = sizes.of(&one, spec, None);
        for record in std::mem::take(&mut group.records) {
            one.records = vec![record];
            let size = sizes.of(&one, spec, None);
            let record = one.records.remove(0);
            if size > sizes.most {
                plan.withheld.push(Withheld {
                    position: record.position,
                    hash: record.hash,
                    reason: Reason::BodyTooLarge,
                });
            } else {
                costs.insert(record.position, size - bare + 1);
                group.records.push(record);
            }
        }
    }
    plan.groups.retain(|g| !g.records.is_empty());
    // An attempt whose candidate's records are all withheld registers nothing.
    hold_own_records(plan, attempts);
    plan.segment = segment(records, plan, accepted);

    let mut parts = Vec::new();
    for mut group in std::mem::take(&mut plan.groups) {
        let Some(spec) = spec_of(&group) else {
            parts.push(group);
            continue;
        };
        let whole = std::mem::take(&mut group.records);
        let bare = sizes.of(&group, spec, None);
        let mut size = bare;
        for record in whole {
            let cost = costs[&record.position];
            if size + cost > sizes.most && !group.records.is_empty() {
                let full = std::mem::take(&mut group.records);
                parts.push(of(&group, full));
                size = bare;
            }
            size += cost;
            group.records.push(record);
        }
        parts.push(group);
    }
    plan.groups = parts;
    let Some(bytes) = plan.segment.clone() else {
        return Ok(());
    };

    // The segment over the whole run, and then, where that fits nowhere, as it
    // is.
    let runs: BTreeSet<&str> = plan
        .groups
        .iter()
        .flat_map(|g| g.records.iter().map(|r| r.run.as_str()))
        .collect();
    let of_run = |r: &Stored| {
        r.entry
            .as_ref()
            .is_some_and(|e| runs.contains(e.run_id.as_str()))
    };
    let whole = records
        .iter()
        .position(of_run)
        .zip(records.iter().rposition(of_run));
    let longest = segment_over(whole, records, plan, accepted);
    for bytes in longest.iter().chain([&bytes]) {
        let signature = (sizes.sign)(bytes);
        let with = Some((bytes.as_slice(), signature.as_deref()));
        let fits = |g: &Group| spec_of(g).is_none_or(|spec| sizes.of(g, spec, with) <= sizes.most);
        // Each part's smallest record, which fits if any of them does.
        let smallest =
            |g: &Group| (0..g.records.len()).min_by_key(|i| costs.get(&g.records[*i].position));
        let carries = |g: &Group| {
            fits(g) || smallest(g).is_some_and(|i| fits(&of(g, vec![g.records[i].clone()])))
        };
        let Some(at) = plan.groups.iter().rposition(carries) else {
            continue;
        };
        let mut part = plan.groups.remove(at);
        if !fits(&part)
            && let Some(i) = smallest(&part)
        {
            let carrier = part.records.remove(i);
            let carrier = of(&part, vec![carrier]);
            plan.groups.push(part);
            part = carrier;
        }
        plan.groups.push(part);
        return Ok(());
    }
    Err(bytes.len())
}

/// The segment's exact bytes (section 3.5): canonical JSON with sorted keys,
/// no insignificant whitespace and no trailing newline. `records` lists
/// every record of the chain from the first this invocation submits to the
/// last, in chain order, each `submitted` when this invocation submits it or
/// the ledger records it accepted, and `withheld` otherwise. The local
/// reason is never written.
fn segment(records: &[Stored], plan: &Plan, accepted: &BTreeSet<String>) -> Option<Vec<u8>> {
    segment_over(None, records, plan, accepted)
}

/// As [`segment`], over the positions of `range` too.
fn segment_over(
    range: Option<(usize, usize)>,
    records: &[Stored],
    plan: &Plan,
    accepted: &BTreeSet<String>,
) -> Option<Vec<u8>> {
    let positions: BTreeSet<usize> = plan
        .groups
        .iter()
        .flat_map(|g| g.records.iter().map(|r| r.position))
        .collect();
    let (first, last) = (*positions.first()?, *positions.last()?);
    let (from, to) = range.unwrap_or((first, last));
    let (first, last) = (first.min(from), last.max(to));
    let quoted = |s: &str| serde_json::to_string(s).expect("a string serializes");
    let marks: Vec<String> = (first..=last)
        .map(|i| {
            let mark = if positions.contains(&i) || accepted.contains(&records[i].hash) {
                "submitted"
            } else {
                "withheld"
            };
            format!(
                "{{\"hash\":{},\"mark\":\"{mark}\"}}",
                quoted(&records[i].hash)
            )
        })
        .collect();
    Some(
        format!(
            "{{\"chain\":{},\"records\":[{}],\"segmentVersion\":1}}",
            quoted(&records[0].hash),
            marks.join(",")
        )
        .into_bytes(),
    )
}

/// A Git remote's URL with its userinfo removed (section 3.5, `subject`):
/// `https://user:token@host/path` and the scp-like `user@host:path` (with or
/// without a password) both lose everything up to the last `@` before the
/// first `/` after the scheme. A claim, not a proof.
#[must_use]
pub fn without_userinfo(url: &str) -> String {
    let (scheme, rest) = match url.split_once("://") {
        Some((scheme, rest)) => (Some(scheme), rest),
        None => (None, url),
    };
    let end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..end];
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    match scheme {
        Some(scheme) => format!("{scheme}://{host}{}", &rest[end..]),
        None => format!("{host}{}", &rest[end..]),
    }
}

/// The Git subject of a revision (section 3.5).
#[must_use]
pub fn git_subject(origin: &str, format: &str, commit: &str, tree: &str) -> GitSubject {
    let oid = |oid: &str| GitOid {
        format: format.to_string(),
        oid: oid.to_string(),
    };
    GitSubject {
        repository: without_userinfo(origin),
        commit: oid(commit),
        tree: Some(oid(tree)),
    }
}

/// The reference a record is declared with (section 3.5's table):
/// `file-bytes-sha256` over the line bytes, and the record hash as the
/// producer's digest under the chain's canonicalization.
#[must_use]
pub fn record_reference(line: &[u8], record_hash: &str, subject: GitSubject) -> Reference {
    let mut reference = Reference::over_file_bytes(RECORD_TYPE, SCHEMA_VERSION, line);
    reference.producer_digest = Some(ProducerDigest {
        construction: Construction::CanonicalRecordSha256 {
            canonicalization_version: CANONICALIZATION.to_string(),
        },
        value: record_hash
            .strip_prefix(RECORD_HASH_PREFIX)
            .unwrap_or(record_hash)
            .to_string(),
    });
    reference.subject = Some(subject);
    reference
}

/// The reference the segment is declared with (section 3.5).
#[must_use]
pub fn segment_reference(bytes: &[u8]) -> Reference {
    Reference::over_file_bytes(SEGMENT_TYPE, SCHEMA_VERSION, bytes)
}

/// The reference a host signature line is declared with (spec 127 section
/// 3.4 rule 4): `file-bytes-sha256` over the line without its newline.
#[must_use]
pub fn signature_reference(line: &[u8]) -> Reference {
    Reference::over_file_bytes(HOST_SIGNATURE_EVIDENCE_TYPE, SCHEMA_VERSION, line)
}

/// One group's submission: the artifacts' bytes in manifest order, and the
/// `submission` field that declares them (section 3.6 rule 3, in spec 038's
/// form). Each record is followed by its signature lines; `segment`, given
/// for the last group only, comes after every record, with its signature
/// line when there is one. Under an attempt's chain the field names the
/// block's `spec`, beside the repository (spec 154 section 3.7).
#[must_use]
pub fn submission(
    repository: &str,
    revision: &str,
    origin: &str,
    format: &str,
    group: &Group,
    segment: Option<(&[u8], Option<&[u8]>)>,
    spec: Option<&str>,
) -> (Vec<u8>, Vec<Vec<u8>>) {
    let mut references = Vec::new();
    let mut artifacts = Vec::new();
    for record in &group.records {
        let subject = git_subject(origin, format, &group.target.commit, &group.tree);
        references.push(record_reference(&record.line, &record.hash, subject));
        artifacts.push(record.line.clone());
        for signature in &record.signatures {
            references.push(signature_reference(signature));
            artifacts.push(signature.clone());
        }
    }
    if let Some((bytes, signature)) = segment {
        references.push(segment_reference(bytes));
        artifacts.push(bytes.to_vec());
        if let Some(signature) = signature {
            references.push(signature_reference(signature));
            artifacts.push(signature.to_vec());
        }
    }
    let mut field = json!({
        "repository": repository,
        "revision": revision,
        "manifest": {
            "submission_version": 1,
            "producer": {"name": "statecraft-cli", "version": env!("CARGO_PKG_VERSION")},
            "artifacts": references,
        },
    });
    if let Some(spec) = spec {
        field["spec"] = spec.into();
    }
    let field = serde_json::to_vec(&field).expect("serializable");
    (field, artifacts)
}

/// One line of the submission ledger (section 3.7): what was sent and what
/// the cell answered. No token and no withheld reason is a member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerLine {
    /// The cell's origin.
    pub cell: String,
    /// The repository id at the cell.
    pub repository: String,
    /// The `RevisionId` submitted against.
    pub revision: String,
    /// `new` or `existing`.
    pub registered: String,
    /// The `Idempotency-Key` the request carried.
    pub idempotency_key: String,
    /// SHA-256 of the answer's bytes.
    pub response_digest: String,
    /// `accepted` or `refused`.
    pub outcome: String,
    /// The record hashes the submission carried, in order.
    pub records: Vec<String>,
    /// The segment's digest, when the submission carried it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segment: Option<String>,
    /// The digest of the chain it was sent under (spec 154 section 3.7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain_digest: Option<String>,
    /// The attestation ids the cell returned.
    #[serde(default)]
    pub attestations: Vec<String>,
}

/// The ledger outcome word of an accepted submission.
pub const ACCEPTED: &str = "accepted";
/// The ledger outcome word of a `4xx`.
pub const REFUSED: &str = "refused";

/// The record hashes a ledger records as accepted by `cell` for
/// `repository` (section 3.1 item 2). A line that does not parse, and a
/// trailing line without its newline, record nothing: the ledger is never
/// the authority, and a lost line causes a harmless resend (section 3.7).
#[must_use]
pub fn accepted(ledger: &[u8], cell: &str, repository: &str) -> BTreeSet<String> {
    ledger
        .split_inclusive(|b| *b == b'\n')
        .filter_map(|l| l.strip_suffix(b"\n"))
        .filter_map(|l| serde_json::from_slice::<LedgerLine>(l).ok())
        .filter(|l| l.outcome == ACCEPTED && l.cell == cell && l.repository == repository)
        .flat_map(|l| l.records)
        .collect()
}

/// The attestation ids of a submission answer: each string of its
/// `attestations` list, and the `id` of each object there.
#[must_use]
pub fn attestations(answer: &Value) -> Vec<String> {
    answer["attestations"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|a| a.as_str().or_else(|| a["id"].as_str()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use statecraft_run::record::Identity;

    const BASE: &str = "1111111111111111111111111111111111111111";
    const CANDIDATE: &str = "2222222222222222222222222222222222222222";
    const MISSING: &str = "3333333333333333333333333333333333333333";

    /// Every commit but [`MISSING`] is an object; its tree is its reverse.
    struct Repo;
    impl Objects for Repo {
        fn tree(&self, commit: &str) -> Option<String> {
            (commit != MISSING).then(|| commit.chars().rev().collect())
        }
    }

    struct Fixture {
        home: tempfile::TempDir,
        chain: Chain,
    }

    const TARGET: &str = "/fixture/123";

    impl Fixture {
        fn new() -> Self {
            let home = tempfile::tempdir().unwrap();
            let (mut chain, _) = Chain::open(home.path(), Path::new(TARGET)).unwrap();
            chain.sign_with(None);
            Fixture { home, chain }
        }

        fn append(&mut self, kind: Kind, run: &str, attempt: u32, subject: &str, detail: Value) {
            let n = self.chain.records().len();
            self.chain
                .append(
                    &format!("{run}/{attempt}/{subject}/{n}"),
                    "2026-12-10T00:00:00Z",
                    &Entry {
                        kind,
                        run_id: run.into(),
                        attempt,
                        subject: subject.into(),
                        idempotency_key: None,
                        detail,
                        effect_id: Identity::Absent,
                    },
                )
                .unwrap();
        }

        fn intent(&mut self, run: &str, attempt: u32, base: &str) {
            self.append(
                Kind::Intent,
                run,
                attempt,
                "prepare-workspace",
                json!({"baseCommit": base, "workOrder": {"host": "host-a"}}),
            );
        }

        fn file(&self) -> Vec<u8> {
            std::fs::read(statecraft_run::record::chain_path(
                self.home.path(),
                Path::new(TARGET),
            ))
            .unwrap()
        }

        fn plan_with(
            &self,
            options: &Options,
            known: &Known<'_>,
            accepted: &BTreeSet<String>,
        ) -> Plan {
            let records = stored(&self.chain);
            plan(
                &Inputs {
                    records: &records,
                    file: &self.file(),
                    signatures: b"",
                    accepted,
                },
                options,
                known,
                &Repo,
            )
        }

        fn plan(&self) -> Plan {
            self.plan_with(&Options::default(), &nothing_known(), &BTreeSet::new())
        }
    }

    fn nothing_known() -> Known<'static> {
        Known::new([], &[], Path::new("/nowhere/repository"))
    }

    fn reason_of(plan: &Plan, position: usize) -> Option<Reason> {
        plan.withheld
            .iter()
            .find(|w| w.position == position)
            .map(|w| w.reason)
    }

    /// R-3: the table of section 3.3, row by row, and nothing beside it.
    #[test]
    fn the_allowlist_is_the_table_of_section_3_3_and_nothing_else() {
        use Kind::*;
        for (subject, kinds) in [
            ("prepare-workspace", &[Intent, Outcome, Reconciliation][..]),
            ("attempt", &[Outcome, Reconciliation][..]),
            ("attempt-session", &[Evidence][..]),
            ("acceptance", &[Evidence][..]),
            ("review-verdict", &[Evidence][..]),
            ("review-decision", &[Evidence][..]),
            ("delivery", &[Evidence][..]),
            ("delivery-result", &[Evidence][..]),
            ("question-answer", &[Evidence][..]),
        ] {
            for kind in [Intent, Outcome, Reconciliation, Accounting, Evidence, Halt] {
                assert_eq!(
                    admitted(subject, kind),
                    kinds.contains(&kind),
                    "{subject} {kind:?}"
                );
            }
        }
        for subject in [
            "question",
            "operator-input",
            "operator-input-state",
            "judge-session",
            "loop",
            "loop-step",
            "halt",
            "resume",
            "stop-confirmed",
            "control-grant",
            "control-revoke",
            "operation",
            "operation-lease",
            "documentation-review",
            "context-delivery",
            "witness-sidecar",
            "wire-evidence-policy",
            "refusals",
            "workspace-preparation",
            "fixed-export-acceptance",
            "question-state",
            "question-defect",
            "provider-stream",
            "",
        ] {
            for kind in [Intent, Outcome, Reconciliation, Accounting, Evidence, Halt] {
                assert!(!admitted(subject, kind), "{subject} {kind:?}");
            }
        }
    }

    /// R-3 and section 3.3: a record outside the table is withheld `subject`
    /// and `--withhold-operator-text` withholds an operator's decision and
    /// every answer, and leaves a policy's decision.
    #[test]
    fn records_are_withheld_by_subject_and_operator_text_only_when_asked() {
        let mut f = Fixture::new();
        f.intent("r", 1, BASE);
        f.append(Kind::Evidence, "r", 1, "question", json!({"call": "text"}));
        f.append(
            Kind::Evidence,
            "r",
            1,
            "operator-input",
            json!({"text": "t"}),
        );
        f.append(
            Kind::Evidence,
            "r",
            1,
            "review-decision",
            json!({"by": {"kind": "operator", "name": "o"}, "reason": "typed"}),
        );
        f.append(
            Kind::Evidence,
            "r",
            1,
            "review-decision",
            json!({"by": {"kind": "policy", "digest": "d", "layer": "l"}, "reason": "policy"}),
        );
        f.append(
            Kind::Evidence,
            "r",
            1,
            "question-answer",
            json!({"reason": "typed"}),
        );
        let plan = f.plan();
        assert_eq!(reason_of(&plan, 1), Some(Reason::Subject));
        assert_eq!(reason_of(&plan, 2), Some(Reason::Subject));
        assert_eq!(plan.submitted(), 4);
        let typed: Vec<usize> = plan.groups[0]
            .records
            .iter()
            .filter(|r| r.operator_text)
            .map(|r| r.position)
            .collect();
        assert_eq!(typed, [3, 5]);

        let withheld = f.plan_with(
            &Options {
                withhold_operator_text: true,
                ..Options::default()
            },
            &nothing_known(),
            &BTreeSet::new(),
        );
        assert_eq!(reason_of(&withheld, 3), Some(Reason::OperatorText));
        assert_eq!(reason_of(&withheld, 4), None);
        assert_eq!(reason_of(&withheld, 5), Some(Reason::OperatorText));
        assert_eq!(withheld.withheld_counts()["operator-text"], 2);
    }

    #[test]
    fn account_labels_withhold_the_whole_record_except_default() {
        let mut f = Fixture::new();
        let placed = |label: &str| json!({"label": label});
        let cases = [
            (json!({"providerAccount": placed("subscription-a")}), true),
            // A pin the launch did not place on: the order alone names it.
            (
                json!({"workOrder": {"providerAccount": "subscription-a"}}),
                true,
            ),
            (
                json!({
                    "providerAccount": placed("default"),
                    "workOrder": {"providerAccount": "subscription-a"},
                }),
                true,
            ),
            (
                json!({"steps": [{"providerAccount": "subscription-a"}]}),
                true,
            ),
            (json!({"providerAccount": ["subscription-a"]}), true),
            (json!({"providerAccount": placed("default")}), false),
            (json!({"workOrder": {"providerAccount": "default"}}), false),
            (json!({"providerAccount": null}), false),
            (json!({}), false),
        ];
        for (detail, _) in &cases {
            let mut detail = detail.clone();
            detail["baseCommit"] = json!(BASE);
            f.append(
                Kind::Intent,
                "r",
                1,
                statecraft_run::session::INTENT_SUBJECT,
                detail,
            );
        }
        let plan = f.plan();
        for (i, (detail, withheld)) in cases.iter().enumerate() {
            let expected = withheld.then_some(Reason::AccountLabel);
            assert_eq!(reason_of(&plan, i), expected, "{detail}");
        }
        assert_eq!(Reason::AccountLabel.word(), "account-label");
        assert_eq!(plan.submitted(), 4);
    }

    /// R-4: a known secret value withholds the record whole, a secret under
    /// eight bytes is not searched for, and the bytes of a submitted record
    /// are the chain line exactly.
    #[test]
    fn a_known_secret_value_withholds_the_record_whole() {
        let mut f = Fixture::new();
        f.intent("r", 1, BASE);
        f.append(
            Kind::Evidence,
            "r",
            1,
            "review-verdict",
            json!({"reason": "saw token-0123456789 and \"quoted\\secret\" in the log"}),
        );
        f.append(
            Kind::Evidence,
            "r",
            1,
            "acceptance",
            json!({"word": "short"}),
        );
        for secret in ["token-0123456789", "\"quoted\\secret\""] {
            let known = Known::new([secret, "short"], &[], Path::new("/nowhere/repository"));
            assert_eq!(known.secrets(), 1, "a value under 8 bytes is not known");
            let plan = f.plan_with(&Options::default(), &known, &BTreeSet::new());
            assert_eq!(reason_of(&plan, 1), Some(Reason::SecretValue), "{secret}");
            assert_eq!(reason_of(&plan, 2), None);
        }
        let plan = f.plan();
        let file = f.file();
        let lines: Vec<&[u8]> = file.split(|b| *b == b'\n').collect();
        for record in &plan.groups[0].records {
            assert_eq!(record.line, lines[record.position]);
        }
    }

    /// R-4 and section 3.4 rule 2: every known prefix withholds; with
    /// `--include-repository-paths` an occurrence inside the repository
    /// root's own is allowed and every other prefix still withholds.
    #[test]
    fn a_known_path_prefix_withholds_unless_it_is_the_repositorys_and_was_asked_for() {
        let known = Known::new(
            [],
            &[
                Path::new("/home/operator"),
                Path::new("/home/operator/.statecraft"),
                Path::new("/tmp/"),
            ],
            Path::new("/home/operator/work/repository"),
        );
        assert!(known.prefixes().contains(&"/tmp".to_string()));
        let workspace = br#"{"k":"/home/operator/work/repository/.statecraft/state/workspaces/r"}"#;
        assert_eq!(known.withholds(workspace, false), Some(Reason::LocalPath));
        assert_eq!(known.withholds(workspace, true), None);
        for line in [
            &br#"{"k":"/home/operator/.statecraft/records/x.jsonl"}"#[..],
            br#"{"k":"/home/operator/other"}"#,
            br#"{"k":"/tmp/scratch"}"#,
            br#"{"a":"/home/operator/work/repository/a","b":"/tmp/b"}"#,
        ] {
            for include in [false, true] {
                assert_eq!(
                    known.withholds(line, include),
                    Some(Reason::LocalPath),
                    "{}",
                    String::from_utf8_lossy(line)
                );
            }
        }
        assert_eq!(known.withholds(br#"{"k":"src/lib.rs"}"#, false), None);

        // A prefix that is a tail of the root's other spelling lies inside
        // the root's occurrence and is the repository's path too.
        let aliased = Known::new(
            [],
            &[Path::new("/var/t")],
            Path::new("/private/var/t/repository"),
        );
        let line = br#"{"k":"/private/var/t/repository/x"}"#;
        assert_eq!(aliased.withholds(line, false), Some(Reason::LocalPath));
        assert_eq!(aliased.withholds(line, true), None);
    }

    /// R-5 and section 3.5 rules 1 to 3: a candidate subject naming a
    /// candidate goes against the candidate with the attempt's base; every
    /// other record against the base with none; a record with no intent, or
    /// whose commit is not an object, is `no-revision`.
    #[test]
    fn each_record_is_grouped_by_the_revision_it_names() {
        let mut f = Fixture::new();
        f.intent("r", 1, BASE);
        f.append(
            Kind::Outcome,
            "r",
            1,
            "attempt",
            json!({"outcome": "completed"}),
        );
        f.append(
            Kind::Evidence,
            "r",
            1,
            "acceptance",
            json!({"candidate": CANDIDATE, "word": "accepted"}),
        );
        f.append(
            Kind::Evidence,
            "r",
            1,
            "acceptance",
            json!({"candidate": null}),
        );
        f.append(
            Kind::Evidence,
            "r",
            1,
            "delivery",
            json!({"id": "delivery-000001", "candidate": CANDIDATE}),
        );
        f.append(
            Kind::Evidence,
            "r",
            1,
            "delivery-result",
            json!({"delivery": "delivery-000001", "head": "h"}),
        );
        f.append(
            Kind::Evidence,
            "r",
            1,
            "review-verdict",
            json!({"candidate": MISSING}),
        );
        f.append(
            Kind::Evidence,
            "r",
            1,
            "review-verdict",
            json!({"candidate": "--upload-pack=x"}),
        );
        f.append(
            Kind::Evidence,
            "other",
            1,
            "acceptance",
            json!({"candidate": CANDIDATE}),
        );
        f.append(Kind::Outcome, "r", 1, "prepare-workspace", json!({}));
        let plan = f.plan();
        assert_eq!(plan.groups.len(), 2);
        let base = &plan.groups[0];
        assert_eq!(
            base.target,
            Target {
                commit: BASE.into(),
                base: None
            }
        );
        assert_eq!(base.tree, BASE.chars().rev().collect::<String>());
        let positions = |g: &Group| g.records.iter().map(|r| r.position).collect::<Vec<_>>();
        assert_eq!(positions(base), [0, 1, 3, 9]);
        assert_eq!(base.records[0].host.as_deref(), Some("host-a"));
        let candidate = &plan.groups[1];
        assert_eq!(
            candidate.target,
            Target {
                commit: CANDIDATE.into(),
                base: Some(BASE.into())
            }
        );
        assert_eq!(positions(candidate), [2, 4, 5]);
        for position in [6, 7, 8] {
            assert_eq!(reason_of(&plan, position), Some(Reason::NoRevision));
        }
        assert_eq!(plan.withheld_counts()["no-revision"], 3);
    }

    /// Section 3.5: the segment's bytes are canonical, list the chain from
    /// the first submitted record to the last, and carry no local reason.
    /// Section 3.1 item 2: an accepted record is not considered again, and
    /// is marked `submitted`.
    #[test]
    fn the_segment_marks_the_range_and_carries_no_reason() {
        let mut f = Fixture::new();
        f.append(Kind::Evidence, "r", 1, "loop-step", json!({}));
        f.intent("r", 1, BASE);
        f.append(Kind::Evidence, "r", 1, "question", json!({}));
        f.append(Kind::Outcome, "r", 1, "attempt", json!({}));
        f.append(Kind::Evidence, "r", 1, "acceptance", json!({}));
        f.append(Kind::Evidence, "r", 1, "halt", json!({}));
        let hashes: Vec<String> = stored(&f.chain).into_iter().map(|r| r.hash).collect();
        let plan = f.plan();
        let expected = format!(
            "{{\"chain\":\"{}\",\"records\":[{{\"hash\":\"{}\",\"mark\":\"submitted\"}},\
             {{\"hash\":\"{}\",\"mark\":\"withheld\"}},{{\"hash\":\"{}\",\"mark\":\"submitted\"}},\
             {{\"hash\":\"{}\",\"mark\":\"submitted\"}}],\"segmentVersion\":1}}",
            hashes[0], hashes[1], hashes[2], hashes[3], hashes[4]
        );
        assert_eq!(
            String::from_utf8(plan.segment.clone().unwrap()).unwrap(),
            expected
        );
        for reason in ["subject", "secret-value", "local-path", "no-revision"] {
            assert!(!expected.contains(reason));
        }

        // The ledger records the attempt outcome as accepted: it is not sent
        // again, and a range that spans it marks it submitted.
        let accepted: BTreeSet<String> = [hashes[3].clone()].into();
        let again = f.plan_with(&Options::default(), &nothing_known(), &accepted);
        assert_eq!(again.submitted(), 2);
        let text = String::from_utf8(again.segment.unwrap()).unwrap();
        assert!(text.contains(&format!(
            "{{\"hash\":\"{}\",\"mark\":\"submitted\"}}",
            hashes[3]
        )));
        assert!(text.contains(&format!(
            "{{\"hash\":\"{}\",\"mark\":\"withheld\"}}",
            hashes[2]
        )));

        let all: BTreeSet<String> = hashes.iter().cloned().collect();
        let nothing = f.plan_with(&Options::default(), &nothing_known(), &all);
        assert_eq!(nothing, Plan::default());
    }

    /// Section 3.1 item 2: `--run` considers that run's records only.
    #[test]
    fn a_run_narrows_what_is_considered() {
        let mut f = Fixture::new();
        f.intent("a", 1, BASE);
        f.intent("b", 1, BASE);
        f.append(Kind::Evidence, "a", 1, "question", json!({}));
        let plan = f.plan_with(
            &Options {
                run: Some("b".into()),
                ..Options::default()
            },
            &nothing_known(),
            &BTreeSet::new(),
        );
        assert_eq!(plan.submitted(), 1);
        assert_eq!(plan.groups[0].records[0].run, "b");
        assert!(plan.withheld.is_empty());
    }

    /// R-2 and section 3.2 item 2: a torn tail is never read, and a line
    /// that is not the record the reader verified is not used.
    #[test]
    fn a_torn_tail_is_not_a_record_and_a_changed_line_is_not_used() {
        let mut f = Fixture::new();
        f.intent("r", 1, BASE);
        f.append(Kind::Outcome, "r", 1, "attempt", json!({"n": 1}));
        let records = stored(&f.chain);
        let mut file = f.file();
        file.extend_from_slice(br#"{"id":"torn","payload":{"subject":"attempt""#);
        let read = lines(&file, &records);
        assert_eq!(read.len(), 2);
        assert!(read.iter().all(Option::is_some));

        let changed = String::from_utf8(f.file())
            .unwrap()
            .replace("\"n\":1", "\"n\":2");
        let read = lines(changed.as_bytes(), &records);
        assert!(read[0].is_some());
        assert!(read[1].is_none());
        let plan = plan(
            &Inputs {
                records: &records,
                file: changed.as_bytes(),
                signatures: b"",
                accepted: &BTreeSet::new(),
            },
            &Options::default(),
            &nothing_known(),
            &Repo,
        );
        assert_eq!(reason_of(&plan, 1), Some(Reason::LineChanged));
    }

    /// R-5: the reference of section 3.5's table, member by member, and the
    /// submission field in spec 038's form with artifacts in manifest order.
    #[test]
    fn a_record_is_declared_with_the_reference_of_section_3_5() {
        let mut f = Fixture::new();
        f.intent("r", 1, BASE);
        let plan = f.plan();
        let group = &plan.groups[0];
        let record = &group.records[0];
        let segment = plan.segment.as_deref().unwrap();
        let (field, artifacts) = submission(
            &"a".repeat(64),
            &"b".repeat(64),
            "https://user:secret-token@example.com/org/repository.git",
            "sha1",
            group,
            Some((segment, Some(b"signature-line"))),
            None,
        );
        assert_eq!(
            artifacts,
            [
                record.line.clone(),
                segment.to_vec(),
                b"signature-line".to_vec()
            ]
        );
        let field: Value = serde_json::from_slice(&field).unwrap();
        assert_eq!(field["repository"], "a".repeat(64));
        assert_eq!(field["revision"], "b".repeat(64));
        assert_eq!(field["manifest"]["submission_version"], 1);
        assert_eq!(field["manifest"]["producer"]["name"], "statecraft-cli");
        let declared = &field["manifest"]["artifacts"];
        assert_eq!(
            declared[0],
            json!({
                "evidence_type": "statecraft-cli/run-record",
                "schema_version": "1",
                "digest": sha256_hex(&record.line),
                "bytes": record.line.len(),
                "construction": "file-bytes-sha256",
                "producer_digest": {
                    "construction": {"canonical-record-sha256":
                        {"canonicalization_version": "attest-ledger-link/0.2.0"}},
                    "value": record.hash.strip_prefix("sha256:").unwrap(),
                },
                "subject": {
                    "repository": "https://example.com/org/repository.git",
                    "commit": {"format": "sha1", "oid": BASE},
                    "tree": {"format": "sha1", "oid": group.tree},
                },
            })
        );
        assert_eq!(
            declared[1]["evidence_type"],
            "statecraft-cli/run-record-segment"
        );
        assert_eq!(declared[1]["digest"], sha256_hex(segment));
        assert_eq!(
            declared[2]["evidence_type"],
            "statecraft-cli/host-signature"
        );
        assert_eq!(declared[2]["schema_version"], "1");
        assert_eq!(declared[2]["construction"], "file-bytes-sha256");
        assert!(!field.to_string().contains("secret-token"));
    }

    #[test]
    fn a_remote_loses_its_userinfo_and_nothing_else() {
        for (url, expected) in [
            ("https://example.com/o/r.git", "https://example.com/o/r.git"),
            (
                "https://user@example.com/o/r.git",
                "https://example.com/o/r.git",
            ),
            (
                "https://u:p@example.com:8443/o/r",
                "https://example.com:8443/o/r",
            ),
            ("ssh://git@example.com/o/r.git", "ssh://example.com/o/r.git"),
            ("git@example.com:o/r.git", "example.com:o/r.git"),
            ("user:secret@example.com:o/r.git", "example.com:o/r.git"),
            ("example.com:o/r@v1", "example.com:o/r@v1"),
            ("https://example.com/o/r@v1", "https://example.com/o/r@v1"),
            ("/srv/git/r.git", "/srv/git/r.git"),
        ] {
            assert_eq!(without_userinfo(url), expected, "{url}");
        }
    }

    /// R-9 and section 3.5, host signatures, rules 1 and 3: each matching
    /// line is carried; a malformed line, a line for another record, a line
    /// over other bytes and a segment line are ignored and withhold nothing.
    #[test]
    fn matching_host_signature_lines_ride_beside_their_record() {
        use statecraft_envelope::sign::Signer;
        let mut f = Fixture::new();
        f.intent("r", 1, BASE);
        f.append(Kind::Outcome, "r", 1, "attempt", json!({}));
        let records = stored(&f.chain);
        let file = f.file();
        let read = lines(&file, &records);
        let (first, second) = (read[0].unwrap(), read[1].unwrap());
        let host = "0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b";
        let sign = |seed: u8, bytes: &[u8], hash: &str| {
            HostSignatureLine::sign(
                &Signer::from_seed(&[seed; 32]),
                HostDomain::RunRecord,
                host,
                bytes,
                Some(hash),
            )
            .unwrap()
            .to_bytes()
        };
        let good = sign(1, first, &records[0].hash);
        let rotated = sign(2, first, &records[0].hash);
        let mut signatures = Vec::new();
        signatures.extend_from_slice(&good);
        signatures.extend_from_slice(b"not a signature line\n");
        // Names the first record's hash, signs the second record's bytes.
        signatures.extend_from_slice(&sign(1, second, &records[0].hash));
        signatures.extend_from_slice(
            &HostSignatureLine::sign(
                &Signer::from_seed(&[1; 32]),
                HostDomain::RunRecordSegment,
                host,
                first,
                None,
            )
            .unwrap()
            .to_bytes(),
        );
        signatures.extend_from_slice(&rotated);
        let plan = plan(
            &Inputs {
                records: &records,
                file: &file,
                signatures: &signatures,
                accepted: &BTreeSet::new(),
            },
            &Options::default(),
            &nothing_known(),
            &Repo,
        );
        let carried = &plan.groups[0].records;
        assert_eq!(
            carried[0].signatures,
            [
                good[..good.len() - 1].to_vec(),
                rotated[..rotated.len() - 1].to_vec()
            ]
        );
        assert!(carried[1].signatures.is_empty());
        assert_eq!(plan.submitted(), 2);
        assert!(plan.withheld.is_empty());
    }

    /// R-7 and R-8: only an accepted line of this cell and repository counts
    /// as accepted; a refused line, another cell's, a malformed line and a
    /// torn one record nothing.
    #[test]
    fn the_ledger_counts_only_what_this_cell_accepted() {
        let line = |cell: &str, repository: &str, outcome: &str, hash: &str| {
            let mut bytes = serde_json::to_vec(&LedgerLine {
                cell: cell.into(),
                repository: repository.into(),
                revision: "r".into(),
                registered: "new".into(),
                idempotency_key: "k".into(),
                response_digest: "d".into(),
                outcome: outcome.into(),
                records: vec![hash.into()],
                segment: None,
                chain_digest: None,
                attestations: vec![],
            })
            .unwrap();
            bytes.push(b'\n');
            bytes
        };
        let mut ledger = Vec::new();
        ledger.extend(line("https://cell", "repo", ACCEPTED, "sha256:a"));
        ledger.extend(line("https://cell", "repo", REFUSED, "sha256:b"));
        ledger.extend(line("https://other", "repo", ACCEPTED, "sha256:c"));
        ledger.extend(line("https://cell", "other", ACCEPTED, "sha256:d"));
        ledger.extend_from_slice(b"{not json}\n");
        let mut torn = line("https://cell", "repo", ACCEPTED, "sha256:e");
        torn.pop();
        ledger.extend(torn);
        assert_eq!(
            accepted(&ledger, "https://cell", "repo"),
            ["sha256:a".to_string()].into()
        );
        let written: Value =
            serde_json::from_slice(line("c", "r", ACCEPTED, "h").strip_suffix(b"\n").unwrap())
                .unwrap();
        let mut keys: Vec<&String> = written.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "attestations",
                "cell",
                "idempotencyKey",
                "outcome",
                "records",
                "registered",
                "repository",
                "responseDigest",
                "revision"
            ]
        );
        assert_eq!(
            attestations(&json!({"attestations": ["a", {"id": "b"}, 3]})),
            ["a", "b"]
        );
    }

    /// Spec 154 section 3.7: the records keep their order, the segment goes in
    /// the last group beside a record that leaves room for it, and where none
    /// does nothing is to be sent.
    #[test]
    fn a_group_over_the_limit_is_split_and_the_segment_keeps_a_record_beside_it() {
        let record = |position: usize, bytes: usize| Submit {
            position,
            hash: format!("sha256:{position:064}"),
            subject: "question-answer".into(),
            run: "r".into(),
            attempt: 1,
            line: vec![b'x'; bytes],
            operator_text: false,
            host: None,
            signatures: Vec::new(),
        };
        let mut f = Fixture::new();
        for _ in 0..60 {
            f.append(Kind::Evidence, "r", 1, "question-answer", json!({}));
        }
        let records = stored(&f.chain);
        let sign = |_: &[u8]| Some(vec![b's'; 300]);
        // The groups' record lengths; those before `done` were accepted.
        let split_after = |most: usize, groups: &[&[usize]], done: &[usize]| {
            let mut position = 0;
            let mut plan = Plan::default();
            for (n, lengths) in groups.iter().enumerate() {
                let mut kept = Vec::new();
                for bytes in *lengths {
                    if !done.contains(&position) {
                        kept.push(record(position, *bytes));
                    }
                    position += 1;
                }
                if !kept.is_empty() {
                    plan.groups.push(Group {
                        target: Target {
                            commit: [BASE, CANDIDATE][n].into(),
                            base: (n == 1).then(|| BASE.into()),
                        },
                        attempt: Some(1),
                        tree: CANDIDATE.into(),
                        records: kept,
                    });
                }
            }
            let sizes = Sizes {
                most,
                chained: BTreeMap::from([(1, "107-x".to_string())]),
                repository: BASE,
                origin: "https://github.com/o/r.git",
                format: "sha1",
                sign: &sign,
            };
            let waits = BTreeMap::from([(1, false)]);
            let accepted = done.iter().map(|i| records[*i].hash.clone()).collect();
            let fitted = fit(&mut plan, &records, &accepted, &waits, &sizes);
            for (i, group) in plan.groups.iter().enumerate() {
                let signature = sign(&[]);
                let segment = plan.segment.as_deref().map(|s| (s, signature.as_deref()));
                let segment = segment.filter(|_| i == plan.groups.len() - 1);
                assert!(fitted.is_err() || sizes.of(group, "107-x", segment) <= most);
            }
            let positions = |g: &Group| g.records.iter().map(|r| r.position).collect::<Vec<_>>();
            let groups: Vec<Vec<usize>> = plan.groups.iter().map(positions).collect();
            let withheld: Vec<usize> = plan.withheld.iter().map(|w| w.position).collect();
            fitted.map(|()| (groups, withheld))
        };
        let split = |most: usize, lengths: &[usize]| split_after(most, &[lengths], &[]);
        let all = split(1 << 20, &[10, 10, 10]);
        assert_eq!(all, Ok((vec![vec![0, 1, 2]], vec![])));
        // The segment fits beside nothing of the last part, nor with the whole
        // of the one before it, whose smallest record then carries it alone.
        // The record over the limit is left out.
        let some = split(20_000, &[9_000, 30_000, 8_000, 18_500]);
        assert_eq!(some, Ok((vec![vec![3], vec![0], vec![2]], vec![1])));
        let parts = split(20_000, &[9_000, 9_000, 9_000, 9_000, 9_000]);
        assert_eq!(parts, Ok((vec![vec![0, 1], vec![2, 3], vec![4]], vec![])));
        // The last part is full without the segment.
        let divided = split(20_000, &[9_600, 9_000]);
        assert_eq!(divided, Ok((vec![vec![0], vec![1]], vec![])));
        assert!(split(20_000, &[18_500]).is_err());
        // A record of another group carries it where the last group's cannot.
        let other = split_after(20_000, &[&[100, 100], &[18_500]], &[]);
        assert_eq!(other, Ok((vec![vec![2], vec![0, 1]], vec![])));

        // One entry of the segment is the difference between the last two parts
        // as one and as two: what was accepted does not change which.
        for middle in (11_000..16_000).step_by(50) {
            let lengths: &[usize] = &[2_900, middle, 18_500];
            let (parts, _) = split_after(20_000, &[lengths], &[]).unwrap();
            let (left, _) = split_after(20_000, &[lengths], &parts[0]).unwrap();
            assert_eq!(left, parts[1..], "{middle}");
        }

        // Run again after a part failed, each part left has the same records.
        for shortest in [200, 900, 1_700, 2_600] {
            let lengths: Vec<usize> = (0..60).map(|i| shortest + (i * 37) % 400).collect();
            let (first, second) = lengths.split_at(35);
            let (parts, _) = split_after(20_000, &[first, second], &[]).unwrap();
            let mut done = Vec::new();
            for (n, part) in parts.iter().enumerate() {
                let (left, _) = split_after(20_000, &[first, second], &done).unwrap();
                assert_eq!(left, parts[n..], "{shortest}: after {n} part(s)");
                done.extend(part);
            }
        }
    }
}
