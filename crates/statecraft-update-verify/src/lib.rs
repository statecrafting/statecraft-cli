//! Verifies a Statecraft update before anything of it runs.
//!
//! [`verify`] takes an updater archive (`Statecraft.app.tar.gz`), its
//! signature and a [`Policy`], and returns the verified bundle's version
//! and the archive's digest, or a typed [`Refusal`]. **All** of these
//! must hold, in this order:
//!
//! 1. the updater signature over the archive bytes verifies against the
//!    public key (checked before anything is unpacked);
//! 2. the archive unpacks to exactly one app bundle, with no entry that
//!    could leave it;
//! 3. the bundle is signed by the expected team under the expected
//!    identifier, checked strictly, nested code and every architecture
//!    included;
//! 4. the worker inside the bundle is signed by the same team under its
//!    own identifier;
//! 5. the bundle is notarized, checked without the network;
//! 6. the bundle's own version is greater than the running one, and is
//!    not a pre-release.
//!
//! The crate depends on no other crate of its workspace, opens no
//! connection and keeps no global state. It has no defaults for the team,
//! the identifiers, the key or the version: the caller passes them.
//!
//! The code signature is checked through the Security framework's static
//! code API, in this process. No program is spawned.

mod archive;
mod code;

use std::fmt;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use base64::Engine;
use sha2::{Digest, Sha256};

pub use archive::{MAX_ENTRIES, MAX_UNPACKED_BYTES};

/// Name of the bundle an archive must hold, and nothing else.
pub const BUNDLE_NAME: &str = "Statecraft.app";
/// Where the worker sits inside the bundle.
pub const WORKER_IN_BUNDLE: &str = "Contents/MacOS/statecraft-host-worker";
/// The stapled notarization ticket inside a bundle.
pub const TICKET_IN_BUNDLE: &str = "Contents/CodeResources";

/// Why an update was refused. The set is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    /// The updater signature is missing, malformed, made with another
    /// key, or does not match the archive.
    BadSignature,
    /// The archive does not unpack to exactly one bundle, or holds an
    /// entry that could leave it.
    BadArchive,
    /// The code is not signed by the expected team, or its signature is
    /// broken.
    WrongTeam,
    /// The code is signed by the team but under another identifier.
    WrongIdentifier,
    /// There is no valid notarization for the bundle.
    NotNotarized,
    /// The bundle's version is not greater than the running one, or is a
    /// pre-release.
    NotNewer,
    /// A file could not be read or written.
    Io,
}

impl Reason {
    /// The name on the wire and in logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::BadSignature => "bad_signature",
            Reason::BadArchive => "bad_archive",
            Reason::WrongTeam => "wrong_team",
            Reason::WrongIdentifier => "wrong_identifier",
            Reason::NotNotarized => "not_notarized",
            Reason::NotNewer => "not_newer",
            Reason::Io => "io",
        }
    }

    pub const ALL: [Reason; 7] = [
        Reason::BadSignature,
        Reason::BadArchive,
        Reason::WrongTeam,
        Reason::WrongIdentifier,
        Reason::NotNotarized,
        Reason::NotNewer,
        Reason::Io,
    ];

    pub fn parse(value: &str) -> Option<Reason> {
        Reason::ALL
            .into_iter()
            .find(|reason| reason.as_str() == value)
    }
}

/// A refusal: the reason, and a detail for the log. The detail never
/// goes into a decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub reason: Reason,
    pub detail: String,
}

impl Refusal {
    pub(crate) fn new(reason: Reason, detail: impl Into<String>) -> Refusal {
        Refusal {
            reason,
            detail: detail.into(),
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.reason.as_str(), self.detail)
    }
}

impl std::error::Error for Refusal {}

/// Who must have signed the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Authority {
    /// A Developer ID Application certificate of this Apple team: the
    /// requirement `anchor apple generic`, the Developer ID intermediate
    /// and leaf markers, and the team as the leaf's organisational unit.
    DeveloperId { team_id: String },
    /// Any other code requirement, in the requirement language. For
    /// tests, where no Developer ID signature exists. A caller that
    /// verifies real updates never uses this.
    Requirement(String),
}

/// Everything [`verify`] holds an update against. No field has a default.
#[derive(Debug, Clone)]
pub struct Policy {
    pub authority: Authority,
    /// Identifier the bundle must be signed under.
    pub bundle_id: String,
    /// Identifier the worker inside the bundle must be signed under.
    pub worker_id: String,
    /// The updater public key, as the Tauri signer prints it: base64 of
    /// a minisign public key file.
    pub public_key: String,
    /// The version that is running. Only a greater one is accepted.
    pub running_version: String,
    /// Whether the bundle must be notarized. Always true for real
    /// updates; a test that signs ad hoc has nothing to notarize.
    pub require_notarization: bool,
    /// Directory under which the bundle is unpacked, each time into a
    /// fresh mode 700 directory of its own.
    pub unpack_root: PathBuf,
    /// Largest archive that is read.
    pub max_archive_bytes: u64,
}

/// An update that passed every check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// From the verified bundle's `Info.plist`.
    pub version: String,
    /// SHA-256 of the archive, 64 lowercase hex characters.
    pub sha256: String,
    /// The fresh directory that holds the unpacked bundle. The caller
    /// owns it now.
    pub unpacked: PathBuf,
    /// `<unpacked>/Statecraft.app`
    pub bundle: PathBuf,
}

fn io(what: &str, path: &Path, error: std::io::Error) -> Refusal {
    Refusal::new(
        Reason::Io,
        format!("cannot {what} {}: {error}", path.display()),
    )
}

/// An Apple team id: ten characters, capitals and digits.
fn is_team_id(value: &str) -> bool {
    value.len() == 10
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// A code signing identifier: reverse-DNS, nothing that could end a
/// quoted string in a requirement.
fn is_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

impl Policy {
    /// The requirement that says who signed, without the identifier.
    fn authority_requirement(&self) -> Result<String, Refusal> {
        match &self.authority {
            Authority::DeveloperId { team_id } => {
                if !is_team_id(team_id) {
                    return Err(Refusal::new(
                        Reason::WrongTeam,
                        "the policy's team id is malformed",
                    ));
                }
                Ok(format!(
                    "anchor apple generic \
                     and certificate 1[field.1.2.840.113635.100.6.2.6] exists \
                     and certificate leaf[field.1.2.840.113635.100.6.1.13] exists \
                     and certificate leaf[subject.OU] = \"{team_id}\""
                ))
            }
            Authority::Requirement(text) => Ok(text.clone()),
        }
    }

    fn check_identifiers(&self) -> Result<(), Refusal> {
        for id in [&self.bundle_id, &self.worker_id] {
            if !is_identifier(id) {
                return Err(Refusal::new(
                    Reason::WrongIdentifier,
                    "the policy's identifier is malformed",
                ));
            }
        }
        Ok(())
    }
}

/// Step 1: the Tauri updater's signature, which is base64 of a minisign
/// signature file, over the whole archive.
fn check_signature(archive: &[u8], signature: &str, public_key: &str) -> Result<(), Refusal> {
    let bad = |detail: String| Refusal::new(Reason::BadSignature, detail);
    let decode = |what: &str, text: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(text.trim())
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or_else(|| bad(format!("the {what} is not base64 text")))
    };
    let key = minisign_verify::PublicKey::decode(&decode("public key", public_key)?)
        .map_err(|e| bad(format!("the public key is unreadable: {e}")))?;
    let signature = minisign_verify::Signature::decode(&decode("signature", signature)?)
        .map_err(|e| bad(format!("the signature is unreadable: {e}")))?;
    // Legacy (not pre-hashed) signatures are not accepted: the signer
    // never makes them.
    key.verify(archive, &signature, false)
        .map_err(|e| bad(format!("the signature does not verify: {e}")))
}

/// Step 6: the version, read from the bundle that was just verified.
fn check_version(bundle: &Path, running: &str) -> Result<String, Refusal> {
    let refuse = |detail: String| Refusal::new(Reason::NotNewer, detail);
    let info = bundle.join("Contents/Info.plist");
    let value = plist::Value::from_file(&info)
        .map_err(|e| Refusal::new(Reason::BadArchive, format!("unreadable Info.plist: {e}")))?;
    let text = value
        .as_dictionary()
        .and_then(|dict| dict.get("CFBundleShortVersionString"))
        .and_then(|version| version.as_string())
        .ok_or_else(|| Refusal::new(Reason::BadArchive, "Info.plist names no version"))?;
    let offered = semver::Version::parse(text).map_err(|e| {
        refuse(format!(
            "the bundle's version {text:?} is not a version: {e}"
        ))
    })?;
    let running = semver::Version::parse(running).map_err(|e| {
        refuse(format!(
            "the running version {running:?} is not a version: {e}"
        ))
    })?;
    if !offered.pre.is_empty() {
        return Err(refuse(format!("{offered} is a pre-release")));
    }
    if offered <= running {
        return Err(refuse(format!("{offered} is not greater than {running}")));
    }
    Ok(offered.to_string())
}

/// The version in a bundle's `Info.plist`, as written there.
pub fn bundle_version(bundle: &Path) -> Option<String> {
    plist::Value::from_file(bundle.join("Contents/Info.plist"))
        .ok()?
        .as_dictionary()?
        .get("CFBundleShortVersionString")?
        .as_string()
        .map(str::to_string)
}

/// A new directory under `root`, mode 700, with a random name.
fn fresh_dir(root: &Path) -> Result<PathBuf, Refusal> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(root)
        .map_err(|e| io("create", root, e))?;
    let mut random = [0u8; 8];
    getrandom::fill(&mut random)
        .map_err(|e| Refusal::new(Reason::Io, format!("no random bytes: {e}")))?;
    let name: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let dir = root.join(format!("unpack-{name}"));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(|e| io("create", &dir, e))?;
    // The mode given to create is subject to the umask.
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
        .map_err(|e| io("restrict", &dir, e))?;
    Ok(dir)
}

fn checks(bytes: &[u8], policy: &Policy, unpacked: &Path) -> Result<(String, PathBuf), Refusal> {
    // 2. Shape of the archive.
    archive::unpack(bytes, unpacked)?;
    let bundle = unpacked.join(BUNDLE_NAME);

    // 3 and 4. Who signed, and as what.
    let authority = policy.authority_requirement()?;
    code::check(&bundle, &authority, &policy.bundle_id, true)?;
    let worker = bundle.join(WORKER_IN_BUNDLE);
    if !fs::symlink_metadata(&worker).is_ok_and(|meta| meta.is_file()) {
        return Err(Refusal::new(
            Reason::BadArchive,
            "the bundle holds no worker",
        ));
    }
    code::check(&worker, &authority, &policy.worker_id, false)?;

    // 5. Notarized, with the ticket in the bundle.
    if policy.require_notarization {
        let ticket = bundle.join(TICKET_IN_BUNDLE);
        if !fs::symlink_metadata(&ticket).is_ok_and(|meta| meta.is_file()) {
            return Err(Refusal::new(
                Reason::NotNotarized,
                "the bundle carries no stapled ticket",
            ));
        }
        code::check_notarized(&bundle)?;
    }

    // 6. Newer than what runs.
    let version = check_version(&bundle, &policy.running_version)?;
    Ok((version, bundle))
}

/// Verifies the archive at `archive` with its `signature` against
/// `policy`. On a refusal nothing is left behind.
pub fn verify(archive: &Path, signature: &str, policy: &Policy) -> Result<Verified, Refusal> {
    policy.check_identifiers()?;
    let size = fs::metadata(archive)
        .map_err(|e| io("read", archive, e))?
        .len();
    if size > policy.max_archive_bytes {
        return Err(Refusal::new(
            Reason::BadArchive,
            format!("the archive is {size} bytes, over the limit"),
        ));
    }
    // Read once: what is verified is what is unpacked.
    let bytes = fs::read(archive).map_err(|e| io("read", archive, e))?;

    // 1. Before anything is unpacked.
    check_signature(&bytes, signature, &policy.public_key)?;

    let unpacked = fresh_dir(&policy.unpack_root)?;
    match checks(&bytes, policy, &unpacked) {
        Ok((version, bundle)) => Ok(Verified {
            version,
            sha256: Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            unpacked,
            bundle,
        }),
        Err(refusal) => {
            let _ = fs::remove_dir_all(&unpacked);
            Err(refusal)
        }
    }
}

/// The single checks on code that is already on disk, for a caller that
/// wants to say which of them an installed bundle passes. [`verify`] is
/// the only way to accept an update.
pub mod installed {
    use std::path::Path;

    use crate::{Authority, Policy, Refusal, code};

    /// Who signed the code at `path`, and under which identifier.
    pub fn check_code(
        path: &Path,
        authority: &Authority,
        identifier: &str,
        nested: bool,
    ) -> Result<(), Refusal> {
        let policy = Policy {
            authority: authority.clone(),
            bundle_id: identifier.to_string(),
            worker_id: identifier.to_string(),
            public_key: String::new(),
            running_version: String::new(),
            require_notarization: false,
            unpack_root: Default::default(),
            max_archive_bytes: 0,
        };
        policy.check_identifiers()?;
        code::check(path, &policy.authority_requirement()?, identifier, nested)
    }

    /// Whether the system holds a valid notarization for the bundle,
    /// asked without the network.
    pub fn check_notarized(bundle: &Path) -> Result<(), Refusal> {
        code::check_notarized(bundle)
    }
}

/// SHA-256 of a file, as [`Verified::sha256`] reports it.
pub fn sha256_file(path: &Path) -> Result<String, Refusal> {
    let bytes = fs::read(path).map_err(|e| io("read", path, e))?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_are_a_closed_set_with_stable_names() {
        let names: Vec<&str> = Reason::ALL.iter().map(|r| r.as_str()).collect();
        assert_eq!(
            names,
            [
                "bad_signature",
                "bad_archive",
                "wrong_team",
                "wrong_identifier",
                "not_notarized",
                "not_newer",
                "io"
            ]
        );
        for reason in Reason::ALL {
            assert_eq!(Reason::parse(reason.as_str()), Some(reason));
        }
        assert_eq!(Reason::parse("ok"), None);
    }

    #[test]
    fn the_developer_id_requirement_is_the_one_in_the_brief() {
        let policy = |team: &str| Policy {
            authority: Authority::DeveloperId {
                team_id: team.into(),
            },
            bundle_id: "ing.statecraft.app".into(),
            worker_id: "ing.statecraft.app.worker".into(),
            public_key: String::new(),
            running_version: "0.5.0".into(),
            require_notarization: true,
            unpack_root: PathBuf::new(),
            max_archive_bytes: 1,
        };
        assert_eq!(
            policy("9U44T2AMMC").authority_requirement().unwrap(),
            "anchor apple generic \
             and certificate 1[field.1.2.840.113635.100.6.2.6] exists \
             and certificate leaf[field.1.2.840.113635.100.6.1.13] exists \
             and certificate leaf[subject.OU] = \"9U44T2AMMC\""
        );
        // Nothing that could end the quoted string gets into it.
        for bad in [
            "",
            "9U44T2AMM",
            "9u44t2ammc",
            "9U44T2AMM\"",
            "9U44T2AMMC or true",
        ] {
            let refusal = policy(bad).authority_requirement().unwrap_err();
            assert_eq!(refusal.reason, Reason::WrongTeam, "{bad:?}");
        }
        let mut odd = policy("9U44T2AMMC");
        odd.worker_id = "ing.statecraft.app\" or identifier \"x".into();
        assert_eq!(
            odd.check_identifiers().unwrap_err().reason,
            Reason::WrongIdentifier
        );
    }

    #[test]
    fn versions_must_be_greater_and_final() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = tmp.path().join(BUNDLE_NAME);
        fs::create_dir_all(bundle.join("Contents")).unwrap();
        let write = |version: &str| {
            fs::write(
                bundle.join("Contents/Info.plist"),
                format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
                     <key>CFBundleShortVersionString</key><string>{version}</string>\
                     </dict></plist>"
                ),
            )
            .unwrap();
        };
        let check = |offered: &str, running: &str| {
            write(offered);
            check_version(&bundle, running).map_err(|refusal| refusal.reason)
        };
        assert_eq!(check("0.5.1", "0.5.0"), Ok("0.5.1".to_string()));
        assert_eq!(check("0.10.0", "0.9.9"), Ok("0.10.0".to_string()));
        assert_eq!(check("1.0.0", "0.5.1"), Ok("1.0.0".to_string()));
        // Equal and lower: no reinstall and no downgrade.
        assert_eq!(check("0.5.0", "0.5.0"), Err(Reason::NotNewer));
        assert_eq!(check("0.4.9", "0.5.0"), Err(Reason::NotNewer));
        assert_eq!(check("0.5.0", "0.5.0-rc.1"), Ok("0.5.0".to_string()));
        // A pre-release is refused whatever it compares to.
        assert_eq!(check("0.5.1-rc.1", "0.5.0"), Err(Reason::NotNewer));
        assert_eq!(check("9.9.9-beta", "0.5.0"), Err(Reason::NotNewer));
        // Not a version at all.
        assert_eq!(check("latest", "0.5.0"), Err(Reason::NotNewer));
        assert_eq!(check("0.5", "0.5.0"), Err(Reason::NotNewer));
        fs::write(bundle.join("Contents/Info.plist"), "not a plist").unwrap();
        assert_eq!(
            check_version(&bundle, "0.5.0").unwrap_err().reason,
            Reason::BadArchive
        );
    }
}
