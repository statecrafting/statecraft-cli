//! What a delegated run sends of a finished attempt (spec 154 section 3.7):
//! the chain of the attempt that did the work, renewed where its lease has
//! ended, and the checks on this host's own records before a request is made.

use crate::application::Response;
use crate::decision::refused;
use crate::delegated::{self, CHAIN_FILE, EXPIRED, NoBlock, Renewer, no_block_answer, not_kept};
use crate::execution_block::{self, Block};
use crate::host_key;
use serde_json::{Value, json};
use statecraft_hosted::api::{Caller, Registered, Under};
use statecraft_hosted::declaration::Declaration;
use statecraft_hosted::executions::{Attempt, Mint};
use statecraft_hosted::{Error as HostedError, Origin};
use statecraft_run::candidate::{self, State};
use statecraft_run::lock::{Held, LockError, try_acquire_file};
use statecraft_run::record::{Chain, Kind};
use statecraft_run::review::Fold;
use statecraft_run::session::{INTENT_SUBJECT, OUTCOME_SUBJECT};
use std::path::{Path, PathBuf};

/// The word for work that no live chain may register any more.
const SCOPE: &str = "delegation-scope";

/// The `RevisionId`s the cell gave this host, in `executions/` of the product
/// home: an id holds the digest of the chain it was registered under, so a
/// commit is registered once.
const REVISIONS: &str = "revisions.jsonl";

/// The branch an attempt's work is delivered on (section 3.6): the one the run
/// first delivered to, or the attempt's own.
#[must_use]
pub fn delivery_branch(fold: &Fold, run: &str, attempt: u32) -> String {
    let first = fold.delivered_attempts().first().copied();
    first
        .filter(|first| *first <= attempt)
        .and_then(|_| fold.delivered())
        .and_then(|d| d.facts.get("branch")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("statecraft/{run}/{attempt}"))
}

/// The `delegation` member of an attempt's intent, for an attempt made under
/// one.
#[must_use]
pub fn recorded(chain: &Chain, run: &str, attempt: u32) -> Option<Value> {
    detail(chain, run, attempt, Kind::Intent, INTENT_SUBJECT)?
        .get("delegation")
        .cloned()
}

fn detail(chain: &Chain, run: &str, attempt: u32, kind: Kind, subject: &str) -> Option<Value> {
    chain
        .entries()
        .into_iter()
        .rfind(|e| {
            e.kind == kind && e.subject == subject && e.run_id == run && e.attempt == attempt
        })
        .map(|e| e.detail)
}

/// Section 3.6: a branch a delegated run pushes, or names to the cell, starts
/// with the block's prefix, compared as text. With no readable prefix, every
/// branch is refused.
///
/// # Errors
///
/// `branch-outside-prefix`.
pub fn within_prefix(delegation: &Value, branch: &str) -> Result<(), Response> {
    let prefix = delegation["block"]["branchPrefix"]
        .as_str()
        .filter(|prefix| !prefix.is_empty());
    let why = match prefix {
        Some(prefix) if branch.starts_with(prefix) => return Ok(()),
        Some(prefix) => format!("{branch} does not start with the block's prefix `{prefix}`"),
        None => "the block names no branch prefix".to_string(),
    };
    Err(refused(
        "branch-outside-prefix",
        format!("{why}; nothing was sent"),
    ))
}

/// Section 3.7, "Checked before it is sent": the recorded parent of `commit`,
/// when the attempt's outcome records it as its committed candidate.
///
/// # Errors
///
/// `not-this-attempts-commit`.
pub fn parent_of(chain: &Chain, run: &str, attempt: u32, commit: &str) -> Result<String, Response> {
    detail(chain, run, attempt, Kind::Outcome, OUTCOME_SUBJECT)
        .and_then(|outcome| candidate::Record::from_detail(&outcome))
        .filter(|c| c.state == State::Committed && c.commit.as_deref() == Some(commit))
        .map(|c| c.parent)
        .ok_or_else(|| {
            refused(
                "not-this-attempts-commit",
                format!(
                    "the outcome of attempt {attempt} of {run} does not record {commit} as its \
                     candidate; nothing was sent"
                ),
            )
        })
}

/// Why a request under a chain gave no answer to go on with.
pub enum Stop {
    /// The chain: its word, and what was met.
    Chain(NoBlock),
    /// Anything else, as for a person's request.
    Request(HostedError),
}

/// One attempt's chain, as a verb that submits presents it.
pub struct AttemptChain {
    home: PathBuf,
    host: PathBuf,
    cell: Origin,
    records: PathBuf,
    asked: Mint,
    branch: String,
    block: Option<Block>,
    /// A later attempt is recorded, so this one is never renewed.
    followed: bool,
    renewed: bool,
}

impl AttemptChain {
    /// The chain of an attempt whose intent records `delegation`, for the cell
    /// and repository its base declares. Nothing is sent.
    ///
    /// # Errors
    ///
    /// The refusal: the attempt's record does not read, `declared` names
    /// another cell or repository, or the branch is outside the prefix.
    pub fn load(
        home: &Path,
        root: &Path,
        chain: &Chain,
        declared: &Declaration,
        (run, attempt): (&str, u32),
        delegation: &Value,
    ) -> Result<Self, Response> {
        let unread = || {
            refused(
                "delegation-invalid",
                format!("attempt {attempt} of {run} records no block that reads; nothing was sent"),
            )
        };
        let asked = asked(delegation).ok_or_else(unread)?;
        let attempts = statecraft_run::session::runs(chain)
            .into_iter()
            .find(|r| r.id == run)
            .map(|r| r.attempts)
            .unwrap_or_default();
        let base = attempts
            .iter()
            .find(|a| a.number == attempt)
            .map(|a| a.base_commit.clone())
            .ok_or_else(unread)?;
        // A signed request is for the cell the run was started at and no other.
        let started = delegated::declared_at(root, &base)?;
        if started.cell != declared.cell || started.repository != declared.repository {
            return Err(refused(
                SCOPE,
                format!(
                    "attempt {attempt} of {run} was started at {} for repository {}; nothing was \
                     sent",
                    started.cell, started.repository
                ),
            ));
        }
        let fold = statecraft_run::review::fold(chain, run);
        let branch = delivery_branch(&fold, run, attempt);
        within_prefix(delegation, &branch)?;
        let places = statecraft_home::launch::Places::of(home, root);
        let records = statecraft_home::launch::AttemptIdentity {
            run_id: run.to_string(),
            attempt,
        }
        .records_dir(&places);
        Ok(Self {
            home: home.to_path_buf(),
            host: host_key::host_dir().unwrap_or_default(),
            cell: started.cell,
            block: latest(&records, &asked),
            records,
            asked,
            branch,
            followed: attempts.iter().any(|a| a.number > attempt),
            renewed: false,
        })
    }

    /// What a plan and the local record say of it.
    #[must_use]
    pub fn describe(&self) -> Value {
        json!({
            "id": self.asked.of.delegation,
            "run": self.asked.of.run,
            "attempt": self.asked.of.attempt,
            "spec": self.asked.spec,
            "branch": self.branch,
            "chainDigest": self.block.as_ref().map(|b| &b.chain_digest),
        })
    }

    /// What a plan says of registering `commit` and of the request after it:
    /// whether the chain is renewed first, and the id the cell already gave.
    /// Nothing is sent.
    ///
    /// # Errors
    ///
    /// The refusal the verb itself would give before it sends anything.
    pub fn plan(&self, commit: &str, base: Option<&str>) -> Result<Value, NoBlock> {
        let over = self.over()?;
        if let Some(why) = over
            && self.followed
        {
            return Err(never_renewed(why));
        }
        let mut plan = self.describe();
        plan["renewed"] = over.is_some().into();
        plan["registeredAs"] = self.registered(&self.revision(commit, base))?.into();
        Ok(plan)
    }

    /// Why the chain kept here cannot be presented now, if it cannot.
    fn over(&self) -> Result<Option<&'static str>, NoBlock> {
        let (host, key) = delegated::identity(&self.host)?;
        Ok(match &self.block {
            None => Some("no chain of it is readable here"),
            Some(b) if b.host != host || b.host_key != key => Some("the host's key was changed"),
            Some(b) if crate::lease::now_ms() >= b.not_after => Some("its lease has ended"),
            Some(_) => None,
        })
    }

    /// Make one request under the chain. It is renewed first where its lease
    /// has ended or the host has another key, and once more where the cell
    /// says that it has expired (section 3.10 rule 1).
    ///
    /// # Errors
    ///
    /// Why there is no answer to go on with.
    pub fn send<T>(
        &mut self,
        request: impl Fn(Caller<'_>) -> Result<T, HostedError>,
    ) -> Result<T, Stop> {
        if let Some(why) = self.over().map_err(Stop::Chain)? {
            self.renew(why).map_err(Stop::Chain)?;
        }
        match self.ask(&request) {
            Err(Stop::Chain((word, _))) if word == EXPIRED && !self.renewed => {
                let why = "the cell says that its lease has ended";
                self.renew(why).map_err(Stop::Chain)?;
                self.ask(&request)
            }
            answer => answer,
        }
    }

    fn ask<T>(&self, request: impl Fn(Caller<'_>) -> Result<T, HostedError>) -> Result<T, Stop> {
        let none = || Stop::Chain((EXPIRED.into(), "the attempt has no chain".into()));
        let block = self.block.as_ref().ok_or_else(none)?;
        let digest = statecraft_envelope::hash::Hash::of(block.chain.as_bytes()).0;
        let sign = |method: &str, path: &str, body: &[u8]| {
            delegated::sign(&self.host, method, path, body, Some(digest))
        };
        request(Caller::Attempt(Under {
            chain: &block.chain,
            sign: &sign,
            spec: &self.asked.spec,
            branch: &self.branch,
        }))
        .map_err(|e| match e {
            HostedError::Delegation(r) => Stop::Chain((r.word.to_string(), r.to_string())),
            other => Stop::Request(other),
        })
    }

    fn renew(&mut self, why: &str) -> Result<(), NoBlock> {
        if self.followed {
            return Err(never_renewed(why));
        }
        self.renewed = true;
        let block = Renewer::new(&self.host, &self.cell, &self.asked).renew()?;
        if self.block.as_ref().is_none_or(|b| b.chain != block.chain) {
            keep_chain(&self.records, &block)?;
        }
        self.block = Some(block);
        Ok(())
    }

    /// Register `commit`, or give the id the cell gave it before: registered
    /// again under a renewed chain it would be a second revision. The kept ids
    /// are locked from the look to the line, so two verbs do not both send it.
    ///
    /// # Errors
    ///
    /// Why it has no id, or the id was not kept.
    pub fn register(
        &mut self,
        commit: &str,
        base: Option<&str>,
        request: impl Fn(Caller<'_>) -> Result<Registered, HostedError>,
    ) -> Result<Registered, Stop> {
        let of = self.revision(commit, base);
        let _held = self.hold().map_err(Stop::Chain)?;
        if let Some(revision) = self.registered(&of).map_err(Stop::Chain)? {
            return Ok(Registered {
                revision,
                existed: true,
            });
        }
        let registered = self.send(request)?;
        let line = json!({
            "of": of,
            "revision": registered.revision,
            "under": self.describe(),
        });
        delegated::append_line(&self.home, REVISIONS, &line).map_err(|(word, detail)| {
            let id = &registered.revision;
            Stop::Chain((
                word,
                format!("the cell registered {commit} as {id}, and that is not kept: {detail}"),
            ))
        })?;
        Ok(registered)
    }

    /// The id the cell gave this host for a revision before.
    fn registered(&self, of: &Value) -> Result<Option<String>, NoBlock> {
        let kept = delegated::kept_lines(&self.home, REVISIONS)?;
        let before = kept.iter().find(|line| line["of"] == *of);
        Ok(before.and_then(|line| line["revision"].as_str().map(str::to_owned)))
    }

    fn hold(&self) -> Result<Held, NoBlock> {
        let path = delegated::kept_at(&self.home, &format!("{REVISIONS}.lock"));
        try_acquire_file(&path).map_err(|e| match e {
            LockError::Busy { .. } => (
                "submission-in-progress".into(),
                "another command registers a revision under a delegation; nothing was sent".into(),
            ),
            LockError::Failed { path, detail } => {
                (delegated::NOT_KEPT.into(), format!("{path}: {detail}"))
            }
        })
    }

    fn revision(&self, commit: &str, base: Option<&str>) -> Value {
        json!({
            "cell": self.cell.as_str(),
            "repository": self.asked.of.repository,
            "commit": commit,
            "base": base,
        })
    }
}

impl Stop {
    /// The answer a verb gives for it; `hosted` reads any other error.
    pub fn answer(self, hosted: impl Fn(&HostedError) -> Response) -> Response {
        match self {
            Stop::Chain((word, detail)) => no_block_answer(&word, &detail),
            Stop::Request(e) => hosted(&e),
        }
    }
}

fn never_renewed(why: &str) -> NoBlock {
    let why = format!("{why}, and a later attempt is recorded, so it is never renewed");
    (SCOPE.into(), why)
}

/// What the attempt's block was asked for, read from its intent.
fn asked(delegation: &Value) -> Option<Mint> {
    let block = &delegation["block"];
    let text = |v: &Value| v.as_str().map(str::to_owned);
    Some(Mint {
        of: Attempt {
            delegation: text(&delegation["id"])?,
            repository: text(&block["repository"])?,
            run: text(&block["run"])?,
            attempt: u32::try_from(block["attempt"].as_u64()?).ok()?,
        },
        spec: text(&block["spec"])?,
        provider: text(&block["provider"])?,
        provider_account: text(&block["providerAccount"])?,
        operations: block["operations"]
            .as_array()?
            .iter()
            .map(text)
            .collect::<Option<_>>()?,
    })
}

/// The latest block kept beside the attempt's launch records. A file that does
/// not read, or is another attempt's, is none: a renewal presents no old chain.
fn latest(records: &Path, asked: &Mint) -> Option<Block> {
    std::fs::read_dir(records)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.strip_prefix(CHAIN_FILE)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|chain| execution_block::read(&chain).ok())
        .filter(|b| b.is_for(asked, &b.host, &b.host_key).is_ok())
        .max_by_key(|b| (b.issued_at, b.not_after))
}

/// Keep a renewed chain in the next file beside the first.
fn keep_chain(records: &Path, block: &Block) -> Result<(), NoBlock> {
    let mut number = 2u32;
    loop {
        let path = records.join(format!("{CHAIN_FILE}.{number}"));
        match host_key::create_new(&path, block.chain.as_bytes()) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            written => return written.map_err(|e| not_kept(&path, &e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use statecraft_run::review::{Delivery, Effect, Recorded};

    /// Section 3.6: an intent that records no readable prefix covers no branch.
    #[test]
    fn no_readable_prefix_refuses_every_branch() {
        let block = |prefix: Value| json!({"block": {"branchPrefix": prefix}});
        for recorded in [
            json!({"block": {}}),
            block(json!("")),
            block(json!(7)),
            Value::Null,
        ] {
            for branch in ["statecraft/r/1", "main", ""] {
                let answer = within_prefix(&recorded, branch).unwrap_err();
                assert_eq!(answer.exit, crate::exit::Exit::Refused);
                assert_eq!(answer.value["reason"], "branch-outside-prefix");
                let said = answer.value["detail"].as_str().unwrap();
                assert!(said.contains("names no branch prefix"), "{said}");
            }
        }
        let named = block(json!("statecraft/r/"));
        assert!(within_prefix(&named, "statecraft/r/1").is_ok());
        assert!(within_prefix(&named, "statecraft/other/1").is_err());
    }

    /// Section 3.6: a redelivery goes to the branch the run first delivered
    /// to; an attempt before that one, or a run never delivered, has its own.
    #[test]
    fn a_redelivery_names_the_branch_first_delivered_to() {
        let delivery = |attempt, state: &str| Recorded {
            id: format!("delivery-{attempt}"),
            attempt,
            digest: String::new(),
            at: String::new(),
            detail: Delivery {
                effect: Effect::PullRequest,
                state: state.into(),
                candidate: String::new(),
                facts: [
                    ("head".to_string(), json!("abc")),
                    ("branch".to_string(), json!("statecraft/r/2")),
                ]
                .into(),
            },
        };
        let mut fold = Fold::default();
        assert_eq!(delivery_branch(&fold, "r", 2), "statecraft/r/2");
        fold.deliveries.push(delivery(2, "failed"));
        assert_eq!(delivery_branch(&fold, "r", 3), "statecraft/r/3");
        fold.deliveries.push(delivery(2, "done"));
        assert_eq!(delivery_branch(&fold, "r", 3), "statecraft/r/2");
        assert_eq!(delivery_branch(&fold, "r", 1), "statecraft/r/1");
    }
}
