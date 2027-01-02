//! The lease of a delegated attempt while its provider runs (spec 154 sections
//! 3.2 and 3.10): when the supervisor asks for a renewal, what an answer does,
//! and when the attempt may run no longer.
//!
//! A renewal is asked on a thread of its own, so that a cell that is slow to
//! answer holds up neither an operator's stop nor the budget. Its answer is
//! taken, and its chain's file written, by the supervisor's poll.

use crate::delegated::{CHAIN_FILE, NoBlock, REVOKED, Renewer};
use crate::execution_block::Block;
use serde_json::{Value, json};
use statecraft_hosted::executions::HUB_REQUIRED;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Section 3.10 rule 3 and spec 217 section 3.1: one that is not answered, or
/// answered `rate-limited`, is asked again at most once a minute.
const AGAIN_MS: u64 = 60_000;

pub(crate) const EXPIRED: &str = "delegation-expired";
/// The detail of [`EXPIRED`] where no answer of the cell's said so.
pub(crate) const LAPSED: &str = "the lease ended and no block follows it";
const LIMITED: &str = "rate-limited";
const UNSIGNED: &str = "request-not-sent";

/// Milliseconds since the Unix epoch, which a block's times are in.
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// What the supervisor does now.
#[derive(Debug, PartialEq, Eq)]
enum Turn {
    /// Nothing.
    Wait,
    /// Ask for a renewal.
    Ask,
    /// End the attempt: the word, and what was met.
    End(String, String),
}

/// When to ask and when to end, with no clock and no cell of its own.
#[derive(Debug)]
struct Schedule {
    not_after: u64,
    /// When to ask next; `None` once no renewal can come.
    ask_at: Option<u64>,
    /// The last answer that was no block.
    last: Option<NoBlock>,
    revoked: bool,
}

/// Half of the time from the block's `issuedAt` to its `notAfter`.
fn half(block: &Block) -> u64 {
    let lease = block.not_after.saturating_sub(block.issued_at);
    block.issued_at.saturating_add(lease / 2)
}

impl Schedule {
    fn of(block: &Block) -> Self {
        Self {
            not_after: block.not_after,
            ask_at: Some(half(block)),
            last: None,
            revoked: false,
        }
    }

    fn turn(&self, now: u64) -> Turn {
        if self.revoked || now >= self.not_after {
            let (word, detail) = self
                .last
                .clone()
                .unwrap_or_else(|| (EXPIRED.to_string(), LAPSED.to_string()));
            return Turn::End(word, detail);
        }
        match self.ask_at {
            Some(at) if now >= at => Turn::Ask,
            _ => Turn::Wait,
        }
    }

    fn renewed(&mut self, block: &Block, now: u64) {
        self.last = None;
        // A block that ends with the Root is the last there can be. Another
        // that comes back unchanged was asked for too early by the cell's
        // clock.
        self.ask_at = match block.root_not_after {
            Some(root) if block.not_after >= root => None,
            None if block.not_after == self.not_after => None,
            _ => Some(half(block).max(now.saturating_add(AGAIN_MS))),
        };
        self.not_after = block.not_after;
    }

    fn refused(&mut self, no: NoBlock, now: u64) {
        // Section 3.10 rule 3: what was not answered is asked again. So is
        // what the cell's bound refused, which lifts within the hour (spec 217
        // section 3.1).
        let again = [HUB_REQUIRED, UNSIGNED, LIMITED].contains(&no.0.as_str());
        self.ask_at = again.then(|| now.saturating_add(AGAIN_MS));
        self.revoked = no.0 == REVOKED;
        self.last = Some(no);
    }
}

/// The lease of the attempt the supervisor runs.
pub struct Lease {
    renewer: Renewer,
    block: Block,
    schedule: Schedule,
    asking: Option<Receiver<Result<Block, NoBlock>>>,
    /// The product home, where the cell's word that ends the delegation is kept.
    home: PathBuf,
    /// Where the chains' files are.
    records: PathBuf,
    renewals: Vec<Value>,
    wrote: Vec<(PathBuf, Vec<u8>)>,
    ended: Option<NoBlock>,
}

impl Lease {
    /// The lease `block` gives, whose chain is kept in `records`.
    #[must_use]
    pub fn new(renewer: Renewer, block: Block, home: PathBuf, records: PathBuf) -> Self {
        Self {
            schedule: Schedule::of(&block),
            renewer,
            block,
            asking: None,
            home,
            records,
            renewals: Vec::new(),
            wrote: Vec::new(),
            ended: None,
        }
    }

    /// One turn of the supervisor: `Some` is why the attempt ends now.
    pub fn poll(&mut self) -> Option<String> {
        self.answered();
        match self.schedule.turn(now_ms()) {
            Turn::Wait => None,
            Turn::Ask => {
                if self.asking.is_none() {
                    self.ask();
                }
                None
            }
            Turn::End(word, detail) => {
                let why = format!("{word}: {detail}; the attempt is interrupted");
                self.ended = Some((word, detail));
                Some(why)
            }
        }
    }

    fn ask(&mut self) {
        let (send, receive) = channel();
        let (renewer, home) = (self.renewer.clone(), self.home.clone());
        // Once the attempt has ended nobody receives, and the answer is lost:
        // the next renewal is answered with the block it gave. A revocation is
        // kept here, so that one is not lost.
        std::thread::spawn(move || {
            let answer = renewer.renew().map_err(|no| renewer.told(&home, no));
            drop(send.send(answer));
        });
        self.asking = Some(receive);
    }

    fn answered(&mut self) {
        let answer = match self.asking.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(answer)) => answer,
            Some(Err(TryRecvError::Disconnected)) => Err((
                UNSIGNED.into(),
                "the renewal ended without an answer".into(),
            )),
        };
        self.asking = None;
        let now = now_ms();
        match answer.and_then(|block| self.keep(block)) {
            Ok(()) => self.schedule.renewed(&self.block, now),
            Err(no) => self.schedule.refused(no, now),
        }
    }

    /// The renewed chain's own file beside the first, and the evidence of it.
    fn keep(&mut self, block: Block) -> Result<(), NoBlock> {
        if block.chain == self.block.chain {
            return Ok(());
        }
        let number = self.renewals.len() + 2;
        let path = self.records.join(format!("{CHAIN_FILE}.{number}"));
        crate::host_key::create_new(&path, block.chain.as_bytes())
            .map_err(|e| crate::delegated::not_kept(&path, &e))?;
        self.wrote.push((path, block.chain.as_bytes().to_vec()));
        self.renewals.push(json!({
            "chainDigest": block.chain_digest,
            "issuedAt": block.issued_at,
            "notAfter": block.not_after,
        }));
        self.block = block;
        Ok(())
    }

    /// The files written here, for the comparison of the attempt's records.
    #[must_use]
    pub fn wrote(&self) -> Vec<(PathBuf, Vec<u8>)> {
        self.wrote.clone()
    }

    /// Whether the lease ended the attempt.
    #[must_use]
    pub fn ended(&self) -> bool {
        self.ended.is_some()
    }

    /// The outcome's `delegation` member: each renewal, and why the attempt
    /// was ended. `None` when there is neither.
    #[must_use]
    pub fn evidence(&self) -> Option<Value> {
        if self.renewals.is_empty() && self.ended.is_none() {
            return None;
        }
        Some(json!({
            "renewals": self.renewals,
            "ended": self.ended.as_ref()
                .map(|(word, detail)| json!({"reason": word, "detail": detail})),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3_600_000;

    fn block(issued_at: u64, not_after: u64, root: Option<u64>) -> Block {
        Block {
            chain: String::new(),
            chain_digest: String::new(),
            repository: String::new(),
            spec: String::new(),
            run: String::new(),
            attempt: 1,
            branch_prefix: String::new(),
            host: String::new(),
            host_key: [0; 32],
            provider: String::new(),
            provider_account: String::new(),
            operations: Vec::new(),
            issued_at,
            not_after,
            root_not_after: root,
        }
    }

    fn no(word: &str) -> NoBlock {
        (word.to_string(), "d".to_string())
    }

    fn ends(word: &str) -> Turn {
        Turn::End(word.to_string(), "d".to_string())
    }

    /// Section 3.2: from half the lease, again from half of the next one, and
    /// no more once the block ends with the Root.
    #[test]
    fn a_renewal_is_asked_from_half_the_lease_until_the_block_ends_with_the_root() {
        let root = Some(7 * HOUR);
        let mut s = Schedule::of(&block(0, 4 * HOUR, root));
        assert_eq!(s.turn(2 * HOUR - 1), Turn::Wait);
        assert_eq!(s.turn(2 * HOUR), Turn::Ask);
        s.renewed(&block(2 * HOUR, 6 * HOUR, root), 2 * HOUR);
        assert_eq!(s.turn(4 * HOUR - 1), Turn::Wait);
        assert_eq!(s.turn(4 * HOUR), Turn::Ask);
        s.renewed(&block(4 * HOUR, 7 * HOUR, root), 4 * HOUR);
        assert_eq!(s.turn(7 * HOUR - 1), Turn::Wait);
        assert!(matches!(s.turn(7 * HOUR), Turn::End(word, _) if word == EXPIRED));
    }

    /// A block that comes back unchanged and does not end with the Root was
    /// asked for too early; where its Root does not read it is the last.
    #[test]
    fn an_unchanged_block_is_asked_for_again_only_before_its_root_ends() {
        for (root, next) in [(Some(9 * HOUR), Turn::Ask), (None, Turn::Wait)] {
            let current = block(0, 4 * HOUR, root);
            let mut s = Schedule::of(&current);
            s.renewed(&current, 2 * HOUR);
            assert_eq!(s.turn(2 * HOUR + AGAIN_MS - 1), Turn::Wait);
            assert_eq!(s.turn(2 * HOUR + AGAIN_MS), next);
        }
    }

    /// Section 3.10 rules 2 to 4, and spec 217 section 3.1.
    #[test]
    fn a_lease_asks_again_after_no_answer_or_a_limit_and_ends_at_once_on_a_revocation() {
        let half = 2 * HOUR;
        for (word, next) in [
            (HUB_REQUIRED, Turn::Ask),
            (UNSIGNED, Turn::Ask),
            (LIMITED, Turn::Ask),
            ("host-request-invalid", Turn::Wait),
            (EXPIRED, Turn::Wait),
            (REVOKED, ends(REVOKED)),
        ] {
            let mut s = Schedule::of(&block(0, 4 * HOUR, None));
            s.refused(no(word), half);
            if word != REVOKED {
                assert_eq!(s.turn(half + AGAIN_MS - 1), Turn::Wait, "{word}");
            }
            assert_eq!(s.turn(half + AGAIN_MS), next, "{word}");
            assert_eq!(s.turn(4 * HOUR), ends(word), "{word}");
        }
    }

    /// Spec 217 section 3.1: a lease whose every renewal is refused for its
    /// rate is asked for no more than once a minute, 120 times in the longest
    /// one, and then ends with that word; another word keeps its own rule.
    #[test]
    fn a_limited_lease_is_asked_for_once_a_minute_until_it_ends() {
        let mut s = Schedule::of(&block(0, 4 * HOUR, None));
        let mut asked = Vec::new();
        for now in (2 * HOUR..4 * HOUR).step_by(1_000) {
            if s.turn(now) == Turn::Ask {
                asked.push(now);
                s.refused(no(LIMITED), now);
            }
        }
        assert_eq!(asked.len(), 120);
        assert!(asked.windows(2).all(|w| w[1] - w[0] >= AGAIN_MS));
        assert_eq!(s.turn(4 * HOUR), ends(LIMITED));

        let mut s = Schedule::of(&block(0, 4 * HOUR, None));
        s.refused(no(LIMITED), 2 * HOUR);
        s.refused(no(REVOKED), 2 * HOUR + AGAIN_MS);
        assert_eq!(s.turn(2 * HOUR + AGAIN_MS), ends(REVOKED));
        // A block that comes after a limit takes the word away.
        let mut s = Schedule::of(&block(0, 4 * HOUR, None));
        s.refused(no(LIMITED), 2 * HOUR);
        s.renewed(&block(2 * HOUR, 6 * HOUR, None), 2 * HOUR + AGAIN_MS);
        assert_eq!(s.turn(4 * HOUR - 1), Turn::Wait);
        assert!(matches!(s.turn(6 * HOUR), Turn::End(word, _) if word == EXPIRED));
    }
}
