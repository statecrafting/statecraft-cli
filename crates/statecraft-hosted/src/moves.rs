//! The hub's route for a "moved" line (spec 129 section 3.3, platform spec 011
//! section 3.6): one run that landed, under a loop, per call.
//!
//! The hub keeps a line once for its repository, run and loop record, so one
//! sent again adds nothing. Its other two lines are not built.

use crate::credential::Credential;
use crate::http::{Http, Route};
use crate::items::{Cite, NotTaken, is_cite, is_ident, is_word, post};
use crate::{Origin, sha256_hex};
use serde_json::json;

const MOVES: Route = Route {
    method: "POST",
    template: "/api/hub/moves",
};

/// The most kinds of act the hub reads on one line.
pub const MAX_HUMAN_ACTS: usize = 64;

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
        for (ok, member) in [
            (is_ident(&self.repository), "repository"),
            (is_ident(&self.run), "run"),
            (is_cite(&self.loop_record), "loop"),
            (is_cite(&self.land), "land"),
            (
                acts.len() <= MAX_HUMAN_ACTS && acts.iter().all(|a| is_word(a)),
                "humanActs",
            ),
        ] {
            if !ok {
                return Err(member);
            }
        }
        Ok(())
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
