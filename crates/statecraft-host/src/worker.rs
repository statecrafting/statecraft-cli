//! The worker (spec 121 section 3.4): one process per host user that dials
//! the enrolled hub, reports the host and decides each delivery once. It
//! opens no socket of its own, executes nothing but this binary's
//! verbs through the [`Answerer`] the caller supplies, and holds no queue of
//! work: a delivery is decided when it arrives or not at all. An act whose
//! verb queued its change is answered once the record says what became of it
//! (spec 189, [`crate::owed`]).

use crate::dir::HostDir;
use crate::enrolment::{self, WorkerState};
use crate::lock::{self, LockError, WorkerLock};
use crate::owed;
use crate::publish::{self, Publisher, Report, Stopped};
use crate::relay::Reply;
use crate::state::{self, Facts, Reader};
use crate::stop::{Signal, Stopper};
use serde::{Deserialize, Serialize};
use serde_json::json;
use statecraft_hosted::credential::{Credential, Store};
use statecraft_hosted::http::Http;
use statecraft_hosted::hub::{self, Acked, Delivery, Directives, HeartbeatAck};
use statecraft_hosted::{Clock, Error, Origin, discovery, grant};

/// The directives file (section 3.4 rule 7).
pub const DIRECTIVES: &str = "directives.json";

/// The longest wait between attempts to reach an unreachable hub, seconds.
pub const MAX_BACKOFF: u64 = 300;

/// How often an exiting worker tries to send an answer it still owes.
pub const SETTLE_TRIES: u32 = 4;

/// The refusal a second worker meets (section 3.4 rule 1).
pub const RUNNING: &str = "worker-running";

/// Why the worker stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The credential is gone or the hub asked for a login.
    LoggedOut,
    /// A renewal was refused; the worker may retry at this instant.
    RenewalRefused(String),
    /// The hub refused the host for a reason a retry does not cure.
    Refused(String),
    /// An approved update was swapped in; the new bundle's worker takes over.
    Updated,
    /// SIGINT or SIGTERM asked for the stop (spec 176 section 3.2).
    Requested(Asked),
    /// A requested stop a second signal or the bound cut short (spec 176
    /// section 3.3).
    Forced(Asked),
    /// The cycle bound a test set was reached.
    Bounded,
}

/// What a stop asked for by a signal reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked {
    /// The first signal received.
    pub signal: Signal,
    /// The answers the hub did not take.
    pub unacked: usize,
}

impl Stop {
    /// One word for the stop.
    pub fn word(&self) -> &'static str {
        match self {
            Stop::LoggedOut => "logged-out",
            Stop::RenewalRefused(_) => "renewal-refused",
            Stop::Refused(_) => "refused",
            Stop::Updated => "updated",
            Stop::Requested(_) => "requested",
            Stop::Forced(_) => "forced",
            Stop::Bounded => "bounded",
        }
    }
}

/// The wait before the one look that follows an acknowledgement in which an
/// act was queued, seconds (spec 189 section 3.3).
const SOON: u64 = 1;

/// How a delivery is answered. The worker calls it once each time a delivery
/// arrives and sends the answer it returns, if one is known; the answerer is
/// where the closed table of section 3.6 lives.
pub trait Answerer {
    /// The answer to `delivery`.
    fn answer(&self, delivery: &Delivery) -> Reply;

    /// Whether an answer replaced the installed bundle, after which the
    /// worker sends what it owes the hub and exits (section 3.8 rule 4).
    fn replaced(&self) -> bool {
        false
    }
}

/// The directives in force and the epoch they came under.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Kept {
    /// The hub's store epoch.
    pub store_epoch: String,
    /// The generation.
    pub generation: u64,
    /// The directives.
    pub directives: Directives,
}

impl Kept {
    /// The directives kept, if any.
    pub fn read(dir: &HostDir) -> Result<Option<Kept>, String> {
        match crate::read_owner_only(&dir.file(DIRECTIVES), 64 * 1024)? {
            None => Ok(None),
            Some(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|e| format!("{DIRECTIVES} is malformed: {e}")),
        }
    }

    fn write(&self, dir: &HostDir) -> std::io::Result<()> {
        let mut bytes = serde_json::to_vec_pretty(self).expect("serializable");
        bytes.push(b'\n');
        crate::write_owner_only(&dir.file(DIRECTIVES), &bytes)
    }
}

/// Apply an acknowledgement's directives (section 3.4 rule 7). Within one
/// store epoch an older generation than the one kept is ignored; under a new
/// epoch, or with none kept, the directives are applied as served. Applying
/// is keeping them in `directives.json`, which admission reads. Answers the
/// generation now applied.
pub fn apply(dir: &HostDir, ack: &HeartbeatAck) -> Result<u64, String> {
    let kept = Kept::read(dir)?;
    if let Some(k) = &kept
        && k.store_epoch == ack.store_epoch
        && ack.generation < k.generation
    {
        return Ok(k.generation);
    }
    Kept {
        store_epoch: ack.store_epoch.clone(),
        generation: ack.generation,
        directives: ack.directives.clone(),
    }
    .write(dir)
    .map_err(|e| format!("{DIRECTIVES} could not be written: {e}"))?;
    Ok(ack.generation)
}

/// What the worker needs.
pub struct Worker<'a> {
    /// The host directory.
    pub dir: &'a HostDir,
    /// The transport.
    pub http: &'a Http,
    /// The enrolled origin.
    pub origin: &'a Origin,
    /// This host's id.
    pub host_id: &'a str,
    /// This binary's version.
    pub version: &'a str,
    /// The heartbeat period, seconds.
    pub heartbeat_secs: u64,
    /// The clock, and the one way the worker waits.
    pub clock: &'a dyn Clock,
    /// How the host is read.
    pub reader: &'a dyn Reader,
    /// How a delivery is answered.
    pub answerer: &'a dyn Answerer,
    /// The updater, for a binary installed from a bundle; `None` for a
    /// development build, which never looks at the channel (section 3.8
    /// rule 6).
    pub updater: Option<&'a crate::update::Updater<'a>>,
    /// Stop after this many heartbeat attempts; `None` in production.
    pub cycles: Option<u64>,
    /// What a signal asks to stop (spec 176).
    pub stopper: &'a Stopper,
}

/// Why the worker did not start.
#[derive(Debug)]
pub enum Refusal {
    /// Another worker holds the lock.
    Running,
    /// The host directory is not owner-only, or could not be read.
    Directory(String),
}

/// Take the worker lock and record that a worker runs (spec 176 section
/// 3.5). The caller holds the lock until the stop word is recorded.
pub fn begin(dir: &HostDir) -> Result<WorkerLock, Refusal> {
    dir.check_owner_only().map_err(Refusal::Directory)?;
    let lock = match lock::acquire(dir) {
        Ok(l) => l,
        Err(LockError::Held) => return Err(Refusal::Running),
        Err(LockError::Io(e)) => return Err(Refusal::Directory(e)),
    };
    WorkerState::record_stop(dir, enrolment::RUNNING)
        .map_err(|e| Refusal::Directory(format!("worker.json: {}", e.kind())))?;
    Ok(lock)
}

impl Worker<'_> {
    /// Take the lock and run until a [`Stop`], on this thread.
    pub fn run(&self) -> Result<Stop, Refusal> {
        let _lock = begin(self.dir)?;
        let stop = self.cycle_until_stopped();
        let _ = WorkerState::record_stop(self.dir, stop.word());
        Ok(stop)
    }

    /// Run until a [`Stop`]. The caller holds [`begin`]'s lock.
    pub fn cycle_until_stopped(&self) -> Stop {
        let store = Store::at(&self.dir.hub_credentials());
        let mut pending: Vec<Acked> = Vec::new();
        let mut worker = WorkerState::read(self.dir)
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut unapplied = json!([]);
        let mut failures: u32 = 0;
        let mut done = 0u64;
        let mut next_check = 0u64;
        let started = self.clock.now();
        let publishing = Http::within(publish::REQUEST);
        let mut replay = true;
        loop {
            if let Some(stop) = self.stopper.requested() {
                return stop;
            }
            if self.cycles.is_some_and(|n| done >= n) {
                return Stop::Bounded;
            }
            done += 1;
            // Section 3.8 rule 2: on start and every six hours.
            if let Some(updater) = self.updater
                && self.clock.now() >= next_check
            {
                updater.check(self.clock.now());
                next_check = self.clock.now() + crate::update::CHECK_SECS;
            }
            let credential = match self.credential(&store) {
                Ok(c) => c,
                Err(stop) => return stop,
            };
            // Spec 189 section 3.3: what became of an act since is in this
            // heartbeat's `acked`.
            pending.extend(self.look(&pending));
            if let Some(stop) = self.stopper.requested() {
                return stop;
            }
            let facts = Facts {
                label: &self.host_id[..8.min(self.host_id.len())],
                version: self.version,
                heartbeat_secs: self.heartbeat_secs,
                applied_generation: worker.applied_generation,
                acked: &pending,
                update: crate::update::report(self.dir),
                unapplied: unapplied.clone(),
                last_input_at: state::last_input_at(self.reader.idle(), self.clock.now(), started),
                push_mode: state::push_mode(self.reader),
            };
            let body = state::heartbeat(self.reader, self.origin.as_str(), &facts);
            if let Some(stop) = self.stopper.requested() {
                return stop;
            }
            let mut wait = self.heartbeat_secs;
            match hub::heartbeat(self.http, self.origin, &credential, self.host_id, &body) {
                Ok(ack) => {
                    failures = 0;
                    // Once a stop is recorded this answer is an abandoned
                    // request's and nothing of it is kept (spec 176 section
                    // 3.1). A signal during the keeping is recorded after it.
                    let kept = self.stopper.keep_heartbeat(|| {
                        match apply(self.dir, &ack) {
                            Ok(generation) => {
                                worker.applied_generation = Some(generation);
                                unapplied = json!([]);
                            }
                            Err(_) => {
                                unapplied = json!([{ "directive": "all", "reason": "not-kept" }]);
                            }
                        }
                        worker.last_contact = Some(self.clock.now());
                        let _ = worker.write(self.dir);
                        owed::taken(self.dir, self.origin.as_str(), &pending);
                    });
                    if let Err(stop) = kept {
                        return stop;
                    }
                    pending.clear();
                    let mut queued = false;
                    for delivery in &ack.deliveries {
                        if let Err(stop) = self.stopper.begin_act() {
                            return stop;
                        }
                        let reply = self.answerer.answer(delivery);
                        queued |= reply == Reply::Queued;
                        // The ack route first; what it does not take goes in
                        // the next heartbeat's `acked`. The answer is decided
                        // once, and its delivery to the hub is at least once:
                        // a reply lost after the hub took it sends the same
                        // answer again, which the hub keeps once per delivery.
                        // A forced stop sends nothing more (spec 176 section
                        // 3.3). An act with no answer yet sends nothing.
                        if let Reply::Known(answer) = reply {
                            self.stopper.answered();
                            if !self.stopper.may_offer() || !self.offer(&credential, &answer) {
                                pending.push(answer);
                            }
                        }
                        self.stopper.end_act();
                        if let Some(stop) = self.stopper.requested() {
                            return stop;
                        }
                        // This process is the replaced binary: it answers no
                        // later delivery, which the hub still holds.
                        if self.answerer.replaced() {
                            self.settle(&credential, pending);
                            return Stop::Updated;
                        }
                    }
                    // After the deliveries, which it must not hold up. The
                    // time it takes is the period's.
                    let began = self.clock.now();
                    if queued {
                        self.clock.sleep(SOON);
                        let found = self.look(&pending);
                        if let Some(stop) = self.stopper.requested() {
                            return stop;
                        }
                        for answer in found {
                            if !self.offer(&credential, &answer) {
                                pending.push(answer);
                            }
                        }
                    }
                    let epoch = &ack.store_epoch;
                    if let Err(stop) = self.publish(&publishing, &credential, epoch, &mut replay) {
                        return stop;
                    }
                    wait = wait.saturating_sub(self.clock.now().saturating_sub(began));
                }
                Err(Error::LoginRequired(_)) => return Stop::LoggedOut,
                Err(Error::Failed { .. }) => {
                    failures = failures.saturating_add(1);
                    self.clock.sleep(backoff(self.heartbeat_secs, failures));
                    continue;
                }
                Err(e) => return Stop::Refused(e.to_string()),
            }
            self.clock.sleep(wait);
        }
    }

    /// The publish step (spec 129 section 3.2) and its report for `host
    /// status`. `replay` is this worker's first step's, until one has read
    /// the projects. Of all its failures a `401` alone stops the worker.
    fn publish(
        &self,
        http: &Http,
        credential: &Credential,
        epoch: &str,
        replay: &mut bool,
    ) -> Result<(), Stop> {
        let at = self.clock.now();
        let done = Publisher {
            dir: self.dir,
            http,
            origin: self.origin,
            credential,
            host_id: self.host_id,
            reader: self.reader,
            clock: self.clock,
            period: self.heartbeat_secs,
            stopper: self.stopper,
        }
        .cycle(epoch, *replay);
        if let Some(stop) = self.stopper.requested() {
            return Err(stop);
        }
        *replay &= done.is_err();
        let logged_out = matches!(&done, Ok(cycle) if cycle.stopped == Some(Stopped::LoggedOut));
        let _ = Report::keep(self.dir, self.origin, at, done);
        if logged_out {
            return Err(Stop::LoggedOut);
        }
        Ok(())
    }

    /// Send one answer on the acknowledgement route; whether the hub took it.
    fn offer(&self, credential: &Credential, answer: &Acked) -> bool {
        let took = hub::ack(self.http, self.origin, credential, self.host_id, answer).is_ok();
        if took {
            owed::taken(self.dir, self.origin.as_str(), [answer]);
            self.stopper.taken();
        }
        took
    }

    /// The answers now known of acts owed that `pending` does not hold. The
    /// caller checks for a stop, which ends the reads this makes.
    fn look(&self, pending: &[Acked]) -> Vec<Acked> {
        let stopped = || self.stopper.requested().is_some();
        let origin = self.origin.as_str();
        let mut found = owed::look(self.dir, self.reader, origin, self.clock.now(), stopped);
        found.retain(|a| pending.iter().all(|p| p.delivery_id() != a.delivery_id()));
        for _ in &found {
            self.stopper.answered();
        }
        found
    }

    /// Send the answers still unsent before exiting. Those of acts that can
    /// queue are also in [`owed::FILE`]; the others are held in memory only,
    /// and the hub would ask again and be told `act-replayed`. An unreachable
    /// hub is tried [`SETTLE_TRIES`] times.
    fn settle(&self, credential: &Credential, mut unsent: Vec<Acked>) {
        for failures in 1..=SETTLE_TRIES {
            unsent.retain(|answer| !self.offer(credential, answer));
            if unsent.is_empty() {
                return;
            }
            self.clock.sleep(backoff(self.heartbeat_secs, failures));
        }
    }

    /// The held credential, renewed late (section 3.3 rule 2).
    fn credential(&self, store: &Store) -> Result<Credential, Stop> {
        let held = match store.load(self.origin) {
            Ok(Some(c)) => c,
            _ => return Err(Stop::LoggedOut),
        };
        if self.clock.now() < held.expires_at() {
            return Ok(held);
        }
        if let Some(stop) = self.stopper.requested() {
            return Err(stop);
        }
        let renewed = discovery::discover(self.http, self.origin).and_then(|endpoints| {
            grant::refresh(
                self.http,
                &endpoints,
                self.origin,
                hub::HOST_CLIENT_ID,
                &held,
                self.clock,
            )
        });
        match renewed {
            Ok(c) => {
                store
                    .save(self.origin, &c)
                    .map_err(|e| Stop::Refused(e.to_string()))?;
                Ok(c)
            }
            Err(Error::LoginRequired(_)) => Err(Stop::LoggedOut),
            Err(Error::Refused(why)) => Err(Stop::RenewalRefused(why)),
            Err(e) => Err(Stop::Refused(e.to_string())),
        }
    }
}

/// The capped backoff after `failures` consecutive unreachable attempts.
pub fn backoff(period: u64, failures: u32) -> u64 {
    period
        .saturating_mul(1u64 << failures.min(16))
        .min(MAX_BACKOFF)
}

/// An answer that refuses every delivery, for a kind outside the set.
pub fn refuse(delivery: &Delivery, reason: &str) -> Acked {
    Acked::new(&delivery.delivery_id, hub::Outcome::Refused, reason)
}
