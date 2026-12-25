//! The hub's route for a "moved" line (spec 129 section 3.3, platform spec 011
//! section 3.6): per call one run that landed, under a loop, one repository's
//! ready set at a commit, or one spec that became approved at a commit.
//!
//! The hub keeps a line once for its repository and what it cites, so one
//! sent again adds nothing.

use crate::credential::Credential;
use crate::http::{Http, Route};
use crate::items::{Cite, NotTaken, is_cite, is_commit, is_ident, is_word, post};
use crate::{Origin, sha256_hex};
use serde_json::json;

const MOVES: Route = Route {
    method: "POST",
    template: "/api/hub/moves",
};

/// The most kinds of act the hub reads on one line.
pub const MAX_HUMAN_ACTS: usize = 64;

/// The most specs the hub reads in one ready set.
pub const MAX_READY: usize = 1000;

/// A run a loop landed, without the publishing host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landed {
    /// The repository.
    pub repository: String,
    /// The run.
    pub run: String,
    /// The `loop` record that closed it with `done`.
    pub loop_record: Cite,
    /// The record of its pull request merged.
    pub land: Cite,
    /// The kinds of act a person took on it, each once; none when nobody did.
    pub human_acts: Vec<String>,
}

impl Landed {
    /// The publish id (spec 129 R-4): the repository, the run and both
    /// records, and no time.
    pub fn id(&self) -> String {
        let records = [&self.loop_record.digest, &self.land.digest];
        let parts = json!(["landed", self.repository, self.run, records]);
        sha256_hex(parts.to_string().as_bytes())
    }

    /// The first member that breaks the hub's rules for it, if any.
    pub fn check(&self) -> Result<(), &'static str> {
        let acts = &self.human_acts;
        first(&[
            (is_ident(&self.repository), "repository"),
            (is_ident(&self.run), "run"),
            (is_cite(&self.loop_record), "loop"),
            (is_cite(&self.land), "land"),
            (
                acts.len() <= MAX_HUMAN_ACTS && acts.iter().all(|a| is_word(a)),
                "humanActs",
            ),
        ])
    }
}

/// Publish one line for `host_id`. One that breaks the hub's own rules is
/// refused here as the hub would refuse it, and not sent.
pub fn landed(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
    line: &Landed,
) -> Result<(), NotTaken> {
    line.check().map_err(NotTaken::member)?;
    let body = json!({
        "move": "landed", "repository": line.repository, "run": line.run,
        "loop": line.loop_record, "land": line.land, "humanActs": line.human_acts,
    });
    post(http, MOVES, origin, credential, host_id, body).map(|_| ())
}

/// The specs ready at a commit, whole: the hub finds what changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadySet {
    /// The repository.
    pub repository: String,
    /// The commit.
    pub commit: String,
    /// The specs' ids.
    pub ready: Vec<String>,
}

impl ReadySet {
    /// The publish id: the repository and the commit, which gives the set.
    pub fn id(&self) -> String {
        let parts = json!(["ready-set", self.repository, self.commit]);
        sha256_hex(parts.to_string().as_bytes())
    }

    /// The first member that breaks the hub's rules for it, if any.
    pub fn check(&self) -> Result<(), &'static str> {
        let ready = &self.ready;
        first(&[
            (is_ident(&self.repository), "repository"),
            (is_commit(&self.commit), "commit"),
            (
                ready.len() <= MAX_READY && ready.iter().all(|s| is_ident(s)),
                "ready",
            ),
        ])
    }
}

/// A spec that became approved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approved {
    /// The repository.
    pub repository: String,
    /// The commit it was read approved at.
    pub commit: String,
    /// The spec's id.
    pub spec: String,
}

impl Approved {
    /// The publish id: the repository, the spec and the commit.
    pub fn id(&self) -> String {
        let parts = json!(["lifecycle", self.repository, self.spec, self.commit]);
        sha256_hex(parts.to_string().as_bytes())
    }

    /// The first member that breaks the hub's rules for it, if any.
    pub fn check(&self) -> Result<(), &'static str> {
        first(&[
            (is_ident(&self.repository), "repository"),
            (is_commit(&self.commit), "commit"),
            (is_ident(&self.spec), "spec"),
        ])
    }
}

fn first(rules: &[(bool, &'static str)]) -> Result<(), &'static str> {
    let broken = rules.iter().find(|(ok, _)| !ok);
    broken.map_or(Ok(()), |(_, member)| Err(member))
}

/// Publish a ready set for `host_id`, held to the hub's rules as [`landed`]
/// holds its line.
pub fn ready_set(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
    set: &ReadySet,
) -> Result<(), NotTaken> {
    set.check().map_err(NotTaken::member)?;
    let body = json!({
        "move": "ready-set", "repository": set.repository, "commit": set.commit,
        "ready": set.ready,
    });
    post(http, MOVES, origin, credential, host_id, body).map(|_| ())
}

/// Publish one spec that became approved for `host_id`, held to the hub's
/// rules as [`landed`] holds its line.
pub fn approved(
    http: &Http,
    origin: &Origin,
    credential: &Credential,
    host_id: &str,
    line: &Approved,
) -> Result<(), NotTaken> {
    line.check().map_err(NotTaken::member)?;
    let body = json!({
        "move": "lifecycle", "repository": line.repository, "commit": line.commit,
        "spec": line.spec, "to": "approved",
    });
    post(http, MOVES, origin, credential, host_id, body).map(|_| ())
}
