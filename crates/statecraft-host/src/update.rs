//! The signed update (spec 121 section 3.8): the channel fetch, staging and
//! verification, and the apply that swaps the bundle.
//!
//! Every address, identifier and key is a constant of this file; no file,
//! variable, flag or hub reply changes one (rule 1). A hub can make a host
//! apply only a release the host itself fetched from the channel, verified
//! and staged, and only the version and release revision it names; a channel
//! can offer anything and has it refused by [`update_verify::verify`].
//!
//! What the host directory holds for it, each owner-only:
//!
//! | Name | What |
//! |---|---|
//! | `updates/staged/` | the archive, its signature and `state.json` (the staged version or the refusal) |
//! | `updates/previous/Statecraft.app` | the bundle the last apply replaced |
//! | `updates/last.json` | the last apply |

use crate::dir::HostDir;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use update_verify::{Authority, Policy, Refusal, Verified};

/// The Apple team every bundle and its worker are signed by. From the
/// prototype seat's `host-worker/src/update.rs` and its `docs/release.md`.
pub const TEAM_ID: &str = "9U44T2AMMC";
/// The bundle's signing identifier (same source).
pub const BUNDLE_ID: &str = "ing.statecraft.app";
/// The worker's signing identifier inside the bundle (same source).
pub const WORKER_ID: &str = "ing.statecraft.app.worker";
/// The updater's public key, as the Tauri signer prints it. Empty until the
/// release workflow's key exists (spec 121 section 5); while it is empty
/// every archive is refused `bad-signature`, so nothing is ever staged.
pub const UPDATER_PUBLIC_KEY: &str = "";

/// The channel's manifest: GitHub Releases of this public repository (owner
/// ruling 2026-11-19; the address draft spec 175 section 3.2 names).
pub const MANIFEST_URL: &str =
    "https://github.com/statecrafting/statecraft-cli/releases/latest/download/latest.json";
const ARCHIVE_URL_PREFIX: &str =
    "https://github.com/statecrafting/statecraft-cli/releases/download/v";
/// The archive's name in a release.
pub const ARCHIVE_NAME: &str = "Statecraft.app.tar.gz";
/// The hosts a manifest or an archive may come from, redirects included
/// (the prototype measured GitHub's chain on 2026-11-19).
pub const CHANNEL_HOSTS: [&str; 2] = ["github.com", "release-assets.githubusercontent.com"];
/// The largest archive read.
pub const MAX_ARCHIVE_BYTES: u64 = 200 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_SIGNATURE_BYTES: u64 = 4 * 1024;
/// The most redirects followed for one fetch.
pub const MAX_REDIRECTS: usize = 5;
/// How often the worker looks at the channel, seconds (rule 2).
pub const CHECK_SECS: u64 = 6 * 3600;

/// The host directory's updates directory.
pub const UPDATES: &str = "updates";
const STAGED: &str = "staged";
const PREVIOUS: &str = "previous";
const STATE: &str = "state.json";
const SIGNATURE: &str = "Statecraft.app.tar.gz.sig";
const LAST: &str = "last.json";

/// Where the archive of `version` is. Its updater signature is the
/// separate asset beside it, [`signature_url`].
pub fn archive_url(version: &str) -> String {
    format!("{ARCHIVE_URL_PREFIX}{version}/{ARCHIVE_NAME}")
}

/// Where the archive's updater signature is.
pub fn signature_url(version: &str) -> String {
    format!("{}.sig", archive_url(version))
}

/// HTTPS to exactly one of [`CHANNEL_HOSTS`]: no user, no port, no other
/// host, nothing relative.
pub fn check_url(address: &str) -> Result<(), String> {
    let rest = address
        .strip_prefix("https://")
        .ok_or_else(|| "not an HTTPS address".to_string())?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..end];
    if CHANNEL_HOSTS.contains(&host) {
        Ok(())
    } else {
        Err("not a host of the channel".to_string())
    }
}

/// One answer to a request.
pub enum Hop {
    /// Look here instead.
    Redirect(String),
    /// The body.
    Body(Box<dyn Read>),
}

/// Why a fetch gave nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelError {
    /// The channel could not be reached; nothing is concluded from it.
    Unreachable(String),
    /// The channel answered with something the rules refuse.
    Refused(String),
}

/// Follow redirects from `address`, each hop held against [`check_url`]
/// before it is asked, and read at most `limit` bytes of the body.
pub fn fetch(
    address: &str,
    limit: u64,
    get: &dyn Fn(&str) -> Result<Hop, ChannelError>,
) -> Result<Vec<u8>, ChannelError> {
    let mut at = address.to_string();
    for _ in 0..=MAX_REDIRECTS {
        check_url(&at).map_err(ChannelError::Refused)?;
        match get(&at)? {
            Hop::Redirect(next) => at = next,
            Hop::Body(reader) => {
                let mut bytes = Vec::new();
                reader
                    .take(limit + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| ChannelError::Unreachable(format!("download: {}", e.kind())))?;
                if bytes.len() as u64 > limit {
                    return Err(ChannelError::Refused(format!("more than {limit} bytes")));
                }
                return Ok(bytes);
            }
        }
    }
    Err(ChannelError::Refused("too many redirects".to_string()))
}

/// Where updates come from.
pub trait Channel {
    /// At most `limit` bytes from `address`.
    fn get(&self, address: &str, limit: u64) -> Result<Vec<u8>, ChannelError>;
}

/// GitHub Releases over HTTPS, redirects followed by [`fetch`] so each hop
/// is checked. No credential is ever sent.
pub struct GitHubReleases {
    agent: ureq::Agent,
}

impl Default for GitHubReleases {
    fn default() -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .https_only(true)
            .timeout_global(Some(std::time::Duration::from_secs(900)))
            .user_agent(concat!("statecraft-cli/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        GitHubReleases { agent }
    }
}

impl Channel for GitHubReleases {
    fn get(&self, address: &str, limit: u64) -> Result<Vec<u8>, ChannelError> {
        fetch(address, limit, &|at| match self.agent.get(at).call() {
            Ok(response) => {
                let status = response.status().as_u16();
                if (300..400).contains(&status) {
                    response
                        .headers()
                        .get("location")
                        .and_then(|v| v.to_str().ok())
                        .map(|next| Hop::Redirect(next.to_string()))
                        .ok_or_else(|| {
                            ChannelError::Refused("a redirect without an address".into())
                        })
                } else if status == 200 {
                    Ok(Hop::Body(Box::new(response.into_body().into_reader())))
                } else {
                    Err(ChannelError::Unreachable(format!(
                        "the channel answered {status}"
                    )))
                }
            }
            // A ureq error renders the URL; only that it failed is kept.
            Err(_) => Err(ChannelError::Unreachable("request failed".to_string())),
        })
    }
}

/// `latest.json`, `statecraft-cli/update-manifest/v1` as draft spec 175
/// section 3.2 gives it: the version, the release revision rule 4 compares,
/// the archive's name and its SHA-256. Unsigned until spec 175 adds
/// `latest.json.sig`, so the archive's updater signature is the one trust
/// check; the manifest only says what to fetch and which release it is.
#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    release: String,
    archive: String,
    sha256: String,
}

/// Whether `s` has the form of the platform's `RevisionId`, the one an
/// approval names (spec 185 section 3.1): 64 lowercase hex digits. A commit id
/// is refused, since a manifest carrying one could be staged and never
/// approved.
pub fn release_valid(s: &str) -> bool {
    crate::state::is_hex64(s)
}

/// A verified, staged update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Staged {
    /// The verified bundle's version.
    pub version: String,
    /// The release revision the verified manifest names for it.
    pub release: String,
    /// SHA-256 of the archive.
    pub sha256: String,
    /// When it was verified, Unix seconds.
    pub verified_at: u64,
}

/// What `updates/staged/state.json` holds: a staged update or the reason
/// the last offer was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Report {
    /// Staged and verified.
    Staged(Staged),
    /// Refused, by its reason word.
    Refused {
        /// The reason word.
        refused: String,
    },
}

/// What `updates/last.json` records of the last apply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Applied {
    /// The version that ran.
    pub from: String,
    /// The version applied.
    pub to: String,
    /// Its release revision.
    pub release: String,
    /// SHA-256 of its archive.
    pub sha256: String,
    /// When, Unix seconds.
    pub at: u64,
}

/// The hosts a `host.update` approval names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hosts {
    /// `"all"`.
    All,
    /// These host ids.
    Listed(Vec<String>),
}

/// A verified `host.update` act's subject (rule 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    /// The release revision.
    pub release: String,
    /// The version.
    pub version: String,
    /// The hosts.
    pub hosts: Hosts,
}

/// What is live on the host when an apply is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Busy {
    /// A question of a live attempt is open.
    pub questions_open: bool,
    /// An attempt is live (section 5, 2026-12-09).
    pub runs_live: bool,
}

impl Busy {
    /// What is live now, read through the host's own verbs. More projects
    /// than the host state lists count as busy, since the rest are unread.
    pub fn read(reader: &dyn crate::state::Reader, origin: &str) -> Busy {
        use crate::state::{self, Facts, MAX_ENTRIES};
        if !state::projects(reader, origin).is_ok_and(|p| p.len() <= MAX_ENTRIES) {
            return Busy {
                questions_open: true,
                runs_live: true,
            };
        }
        Busy::of(&state::host_state(
            reader,
            origin,
            &Facts {
                label: "",
                version: "",
                heartbeat_secs: 0,
                applied_generation: None,
                acked: &[],
                update: Value::Null,
                unapplied: Value::Null,
                // Not read here: only questions and attempts are.
                last_input_at: Value::Null,
                push_mode: Value::Null,
            },
        ))
    }

    /// From a `statecraft-cli/host-state/v1` value. A member the host could
    /// not read counts as busy: an apply is refused rather than risked.
    pub fn of(host_state: &Value) -> Busy {
        let busy = |member: &str| {
            host_state
                .get(member)
                .and_then(Value::as_array)
                .is_none_or(|a| !a.is_empty())
        };
        Busy {
            questions_open: busy("questions"),
            runs_live: busy("attempts"),
        }
    }
}

/// The answer to an apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applying {
    /// Swapped in; the worker answers `ok` and exits.
    Applied(Applied),
    /// Refused, nothing swapped.
    Refused(String),
    /// The swap failed and was undone.
    Failed(String),
}

/// How a staged archive is verified: archive, signature, unpack root.
pub type Verify<'a> = dyn Fn(&Path, &str, &Path) -> Result<Verified, Refusal> + 'a;

/// The verification an installed host holds every update to: the
/// constants of this file, Developer ID and notarization required.
pub fn verify_real(
    running_version: &str,
) -> impl Fn(&Path, &str, &Path) -> Result<Verified, Refusal> {
    let running = running_version.to_string();
    move |archive, signature, unpack_root| {
        update_verify::verify(
            archive,
            signature,
            &Policy {
                authority: Authority::DeveloperId {
                    team_id: TEAM_ID.to_string(),
                },
                bundle_id: BUNDLE_ID.to_string(),
                worker_id: WORKER_ID.to_string(),
                public_key: UPDATER_PUBLIC_KEY.to_string(),
                running_version: running.clone(),
                require_notarization: true,
                unpack_root: unpack_root.to_path_buf(),
                max_archive_bytes: MAX_ARCHIVE_BYTES,
            },
        )
    }
}

/// A verifier's reason as a reason word: `bad_signature` is sent as
/// `bad-signature`.
pub fn word(refusal: &Refusal) -> String {
    refusal.reason.as_str().replace('_', "-")
}

/// `<X>/Statecraft.app` when `executable` sits in its `Contents/MacOS/`.
/// A development build is in none, and never updates itself (rule 6).
pub fn bundle_of(executable: &Path) -> Option<PathBuf> {
    let resolved = executable.canonicalize().ok()?;
    let macos = resolved.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    (macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.file_name()? == update_verify::BUNDLE_NAME)
        .then(|| bundle.to_path_buf())
}

/// Replace `installed` by `new` with two renames, `installed` going to
/// `previous`; when the second fails the first is undone.
pub fn swap(
    installed: &Path,
    previous: &Path,
    new: &Path,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    rename(installed, previous)
        .map_err(|e| format!("cannot move the bundle away: {}", e.kind()))?;
    rename(new, installed).map_err(|e| match rename(previous, installed) {
        Ok(()) => format!("cannot move the update into place: {}", e.kind()),
        Err(undo) => format!(
            "cannot move the update into place: {}; and cannot put the bundle back: {}",
            e.kind(),
            undo.kind()
        ),
    })
}

fn private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

fn updates(dir: &HostDir) -> PathBuf {
    dir.file(UPDATES)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = crate::read_owner_only(path, 64 * 1024).ok()??;
    serde_json::from_slice(&bytes).ok()
}

/// The staged update or refusal, if any.
pub fn staged(dir: &HostDir) -> Option<Report> {
    read_json(&updates(dir).join(STAGED).join(STATE))
}

/// The last apply, if any.
pub fn last(dir: &HostDir) -> Option<Applied> {
    read_json(&updates(dir).join(LAST))
}

/// The `update` member as `host status` and the heartbeat report it:
/// `{ "staged", "last" }`, each `"none"` when there is nothing.
pub fn report(dir: &HostDir) -> Value {
    json!({
        "staged": staged(dir).map_or(json!("none"), |r| json!(r)),
        "last": last(dir).map_or(json!("none"), |a| json!(a)),
    })
}

fn newer(offered: &str, running: &str) -> Option<bool> {
    let offered = semver::Version::parse(offered).ok()?;
    let running = semver::Version::parse(running).ok()?;
    Some(offered > running)
}

/// The updater: a channel, a verifier, the running version and where the
/// running bundle is installed, if it is.
pub struct Updater<'a> {
    /// The host directory.
    pub dir: &'a HostDir,
    /// This binary's version.
    pub running_version: &'a str,
    /// Where updates come from.
    pub channel: &'a dyn Channel,
    /// How a staged archive is verified.
    pub verify: &'a Verify<'a>,
    /// The installed bundle; `None` for a development build.
    pub installed: Option<PathBuf>,
}

impl Updater<'_> {
    fn staged_dir(&self) -> PathBuf {
        updates(self.dir).join(STAGED)
    }

    fn archive(&self) -> PathBuf {
        self.staged_dir().join(ARCHIVE_NAME)
    }

    fn set(&self, report: &Report) {
        let mut bytes = serde_json::to_vec_pretty(report).expect("serializable");
        bytes.push(b'\n');
        let _ = private_dir(&self.staged_dir())
            .and_then(|()| crate::write_owner_only(&self.staged_dir().join(STATE), &bytes));
    }

    fn clear(&self) {
        let _ = std::fs::remove_dir_all(self.staged_dir());
    }

    fn refuse(&self, reason: &str) {
        self.clear();
        self.set(&Report::Refused {
            refused: reason.to_string(),
        });
    }

    fn verify_staged(&self) -> Result<Verified, Refusal> {
        let signature =
            std::fs::read_to_string(self.staged_dir().join(SIGNATURE)).unwrap_or_default();
        (self.verify)(&self.archive(), &signature, &self.staged_dir())
    }

    /// Rule 2: look at the channel. A newer version is downloaded into
    /// `updates/staged/`, verified and reported staged; an offer the host
    /// will not take is reported by its reason; an unreachable channel
    /// changes nothing. A staged update no longer newer than the running
    /// version is dropped.
    pub fn check(&self, now: u64) {
        if let Some(Report::Staged(s)) = staged(self.dir)
            && (newer(&s.version, self.running_version) != Some(true) || !self.archive().is_file())
        {
            self.clear();
        }
        let manifest = match self.channel.get(MANIFEST_URL, MAX_MANIFEST_BYTES) {
            Ok(bytes) => bytes,
            Err(ChannelError::Unreachable(_)) => return,
            Err(ChannelError::Refused(_)) => return self.refuse("channel"),
        };
        let Ok(manifest) = serde_json::from_slice::<Manifest>(&manifest) else {
            return self.refuse("channel");
        };
        if !release_valid(&manifest.release)
            || manifest.archive != ARCHIVE_NAME
            || manifest.sha256.len() != 64
        {
            return self.refuse("channel");
        }
        match newer(&manifest.version, self.running_version) {
            None => return self.refuse("channel"),
            // Nothing newer: nothing staged, nothing refused.
            Some(false) => return self.clear(),
            Some(true) => {}
        }
        if let Some(Report::Staged(s)) = staged(self.dir)
            && s.version == manifest.version
            && s.release == manifest.release
        {
            return;
        }
        let fetched = self
            .channel
            .get(&archive_url(&manifest.version), MAX_ARCHIVE_BYTES)
            .and_then(|archive| {
                let signature = self
                    .channel
                    .get(&signature_url(&manifest.version), MAX_SIGNATURE_BYTES)?;
                Ok((archive, signature))
            });
        let (bytes, signature) = match fetched {
            Ok(b) => b,
            Err(ChannelError::Unreachable(_)) => return,
            Err(ChannelError::Refused(_)) => return self.refuse("channel"),
        };
        self.clear();
        let written = private_dir(&self.staged_dir())
            .and_then(|()| crate::write_owner_only(&self.archive(), &bytes))
            .and_then(|()| crate::write_owner_only(&self.staged_dir().join(SIGNATURE), &signature));
        if written.is_err() {
            return self.refuse("io");
        }
        // The download is the archive the manifest names.
        if update_verify::sha256_file(&self.archive()).ok().as_deref()
            != Some(manifest.sha256.as_str())
        {
            return self.refuse("channel");
        }
        match self.verify_staged() {
            Ok(v) => {
                let _ = std::fs::remove_dir_all(&v.unpacked);
                // The bundle's own version must be the one the manifest
                // names the release revision for.
                if v.version != manifest.version {
                    return self.refuse("channel");
                }
                self.set(&Report::Staged(Staged {
                    version: v.version,
                    release: manifest.release,
                    sha256: v.sha256,
                    verified_at: now,
                }));
            }
            Err(r) => self.refuse(&word(&r)),
        }
    }

    /// Rule 4: apply the staged update for a verified `host.update`
    /// approval naming it.
    pub fn apply(&self, approval: &Approval, host_id: &str, busy: Busy, now: u64) -> Applying {
        let refused = |w: &str| Applying::Refused(w.to_string());
        let Some(installed) = self.installed.clone() else {
            return refused("not-installed-from-bundle");
        };
        let named = match &approval.hosts {
            Hosts::All => true,
            Hosts::Listed(ids) => ids.iter().any(|id| id == host_id),
        };
        if !named {
            return refused("host-not-named");
        }
        let Some(Report::Staged(s)) = staged(self.dir) else {
            return refused("nothing-staged");
        };
        if s.version != approval.version {
            return refused("nothing-staged");
        }
        if s.release != approval.release {
            return refused("release-mismatch");
        }
        if busy.questions_open {
            return refused("questions-open");
        }
        if busy.runs_live {
            return refused("runs-live");
        }
        // Verified again, from the archive.
        let v = match self.verify_staged() {
            Ok(v) => v,
            Err(r) => {
                let w = word(&r);
                self.refuse(&w);
                return Applying::Refused(w);
            }
        };
        if v.version != s.version || v.sha256 != s.sha256 {
            let _ = std::fs::remove_dir_all(&v.unpacked);
            self.refuse("staged-changed");
            return refused("staged-changed");
        }
        let previous_dir = updates(self.dir).join(PREVIOUS);
        let previous = previous_dir.join(update_verify::BUNDLE_NAME);
        let _ = std::fs::remove_dir_all(&previous);
        let swapped = private_dir(&previous_dir)
            .map_err(|e| e.kind().to_string())
            .and_then(|()| {
                swap(&installed, &previous, &v.bundle, &|a, b| {
                    std::fs::rename(a, b)
                })
            });
        if swapped.is_err() {
            let _ = std::fs::remove_dir_all(&v.unpacked);
            return Applying::Failed("not-writable".to_string());
        }
        let applied = Applied {
            from: self.running_version.to_string(),
            to: v.version,
            release: s.release,
            sha256: v.sha256,
            at: now,
        };
        let mut bytes = serde_json::to_vec_pretty(&applied).expect("serializable");
        bytes.push(b'\n');
        let _ = crate::write_owner_only(&updates(self.dir).join(LAST), &bytes);
        self.clear();
        Applying::Applied(applied)
    }
}
