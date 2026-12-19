//! `verify` against real bundles, signed ad hoc for the test, and against
//! archives made to be refused. Each refusal has its own reason, and
//! none leaves anything behind.
//!
//! The Developer ID requirement itself cannot be satisfied here, where no
//! such signature exists: it is exercised by the release workflow, on the
//! bundle it has just signed and notarized.
#![cfg(target_os = "macos")]

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::Engine;
use update_verify::{Authority, Policy, Reason, Refusal, Verified, verify};

const BUNDLE_ID: &str = "ing.statecraft.app";
const WORKER_ID: &str = "ing.statecraft.app.worker";
/// True of every ad hoc signature, and of nothing Apple anchors.
const AD_HOC: &str = "!(anchor apple generic)";

fn b64(text: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(text)
}

/// An updater key pair as the Tauri signer makes it.
struct Key {
    pair: minisign::KeyPair,
}

impl Key {
    fn new() -> Key {
        Key {
            pair: minisign::KeyPair::generate_unencrypted_keypair().unwrap(),
        }
    }

    fn public(&self) -> String {
        b64(&self.pair.pk.to_box().unwrap().to_string())
    }

    fn sign(&self, bytes: &[u8]) -> String {
        let signature =
            minisign::sign(Some(&self.pair.pk), &self.pair.sk, bytes, None, None).unwrap();
        b64(&signature.to_string())
    }
}

fn codesign(args: &[&str], path: &Path) {
    let out = Command::new("/usr/bin/codesign")
        .args(args)
        .arg(path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "codesign {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

struct Spec<'a> {
    version: &'a str,
    bundle_id: &'a str,
    worker_id: &'a str,
    sign: bool,
}

impl Default for Spec<'_> {
    fn default() -> Self {
        Spec {
            version: "0.5.1",
            bundle_id: BUNDLE_ID,
            worker_id: WORKER_ID,
            sign: true,
        }
    }
}

/// Builds `Statecraft.app` in `dir`: this test's own binary stands in
/// for the app and for the worker.
fn bundle(dir: &Path, spec: &Spec) -> PathBuf {
    let app = dir.join("Statecraft.app");
    let macos = app.join("Contents/MacOS");
    fs::create_dir_all(&macos).unwrap();
    fs::create_dir_all(app.join("Contents/Resources")).unwrap();
    fs::write(app.join("Contents/Resources/note.txt"), "a resource").unwrap();
    fs::write(
        app.join("Contents/Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{id}</string>
<key>CFBundleExecutable</key><string>statecraft-app</string>
<key>CFBundleName</key><string>Statecraft</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
<key>CFBundleVersion</key><string>{version}</string>
</dict></plist>
"#,
            id = spec.bundle_id,
            version = spec.version
        ),
    )
    .unwrap();
    let me = std::env::current_exe().unwrap();
    for name in ["statecraft-app", "statecraft-host-worker"] {
        fs::copy(&me, macos.join(name)).unwrap();
        fs::set_permissions(macos.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    if spec.sign {
        // The worker first, under its own identifier; then the bundle
        // around it, which seals it.
        codesign(
            &["--force", "--sign", "-", "--identifier", spec.worker_id],
            &macos.join("statecraft-host-worker"),
        );
        codesign(
            &["--force", "--sign", "-", "--identifier", spec.bundle_id],
            &app,
        );
    }
    app
}

/// `Statecraft.app.tar.gz` of the bundle in `dir`.
fn pack(dir: &Path) -> Vec<u8> {
    let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::fast(),
    ));
    builder.follow_symlinks(false);
    builder
        .append_dir_all("Statecraft.app", dir.join("Statecraft.app"))
        .unwrap();
    builder.into_inner().unwrap().finish().unwrap()
}

struct Case {
    tmp: tempfile::TempDir,
    key: Key,
}

impl Case {
    fn new() -> Case {
        Case {
            tmp: tempfile::tempdir().unwrap(),
            key: Key::new(),
        }
    }

    fn source(&self) -> PathBuf {
        let dir = self.tmp.path().join("source");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn unpack_root(&self) -> PathBuf {
        self.tmp.path().join("updates")
    }

    fn policy(&self) -> Policy {
        Policy {
            authority: Authority::Requirement(AD_HOC.into()),
            bundle_id: BUNDLE_ID.into(),
            worker_id: WORKER_ID.into(),
            public_key: self.key.public(),
            running_version: "0.5.0".into(),
            require_notarization: false,
            unpack_root: self.unpack_root(),
            max_archive_bytes: 200 * 1024 * 1024,
        }
    }

    fn write(&self, bytes: &[u8]) -> PathBuf {
        let path = self.tmp.path().join("Statecraft.app.tar.gz");
        fs::write(&path, bytes).unwrap();
        path
    }

    /// Builds, packs and signs a bundle, and verifies it.
    fn run(&self, spec: &Spec, policy: &Policy) -> Result<Verified, Refusal> {
        bundle(&self.source(), spec);
        let bytes = pack(&self.source());
        verify(&self.write(&bytes), &self.key.sign(&bytes), policy)
    }

    /// Verifies crafted archive bytes, correctly signed.
    fn run_bytes(&self, bytes: &[u8]) -> Result<Verified, Refusal> {
        verify(&self.write(bytes), &self.key.sign(bytes), &self.policy())
    }

    /// Nothing is left under the unpack root.
    fn left_behind(&self) -> Vec<String> {
        fs::read_dir(self.unpack_root())
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn refused(&self, result: Result<Verified, Refusal>, reason: Reason) -> Refusal {
        let refusal = result.expect_err("must be refused");
        assert_eq!(refusal.reason, reason, "{refusal}");
        assert_eq!(self.left_behind(), Vec::<String>::new(), "after {refusal}");
        refusal
    }
}

#[test]
fn a_correctly_signed_newer_bundle_is_accepted() {
    let case = Case::new();
    let verified = case.run(&Spec::default(), &case.policy()).unwrap();

    assert_eq!(verified.version, "0.5.1");
    let archive = fs::read(case.tmp.path().join("Statecraft.app.tar.gz")).unwrap();
    assert_eq!(
        verified.sha256,
        update_verify::sha256_file(&case.tmp.path().join("Statecraft.app.tar.gz")).unwrap()
    );
    assert_eq!(verified.sha256.len(), 64);
    assert!(!archive.is_empty());
    // Unpacked into a fresh private directory under the root.
    assert_eq!(verified.unpacked.parent().unwrap(), case.unpack_root());
    assert_eq!(
        fs::metadata(&verified.unpacked)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(verified.bundle, verified.unpacked.join("Statecraft.app"));
    assert!(
        verified
            .bundle
            .join("Contents/MacOS/statecraft-host-worker")
            .is_file()
    );
    assert_eq!(case.left_behind().len(), 1);
    // A second run gets a directory of its own.
    let bytes = pack(&case.source());
    let again = verify(&case.write(&bytes), &case.key.sign(&bytes), &case.policy()).unwrap();
    assert_ne!(again.unpacked, verified.unpacked);
}

#[test]
fn a_changed_archive_a_wrong_key_and_a_missing_signature_are_refused() {
    let case = Case::new();
    bundle(&case.source(), &Spec::default());
    let bytes = pack(&case.source());
    let signature = case.key.sign(&bytes);
    let policy = case.policy();

    // One byte flipped, in the middle and at the end.
    for at in [bytes.len() / 2, bytes.len() - 1] {
        let mut changed = bytes.clone();
        changed[at] ^= 0x01;
        case.refused(
            verify(&case.write(&changed), &signature, &policy),
            Reason::BadSignature,
        );
    }
    // Signed by another key.
    let other = Key::new();
    case.refused(
        verify(&case.write(&bytes), &other.sign(&bytes), &policy),
        Reason::BadSignature,
    );
    // Verified against another key.
    let mut wrong = case.policy();
    wrong.public_key = other.public();
    case.refused(
        verify(&case.write(&bytes), &signature, &wrong),
        Reason::BadSignature,
    );
    // No signature, and things that are not one.
    for missing in ["", "   ", "not base64 !!", &b64("not a signature")] {
        case.refused(
            verify(&case.write(&bytes), missing, &policy),
            Reason::BadSignature,
        );
    }
    // The signature is checked before anything is unpacked.
    assert!(!case.unpack_root().exists());
}

#[test]
fn a_bundle_not_signed_by_the_team_is_refused() {
    // Ad hoc signed, held against the Developer ID requirement.
    let case = Case::new();
    let mut policy = case.policy();
    policy.authority = Authority::DeveloperId {
        team_id: "9U44T2AMMC".into(),
    };
    case.refused(case.run(&Spec::default(), &policy), Reason::WrongTeam);

    // Not signed at all.
    let case = Case::new();
    let unsigned = Spec {
        sign: false,
        ..Spec::default()
    };
    case.refused(case.run(&unsigned, &case.policy()), Reason::WrongTeam);

    // Signed, then changed: a resource, and the worker.
    for change in [
        "Contents/Resources/note.txt",
        "Contents/MacOS/statecraft-host-worker",
    ] {
        let case = Case::new();
        let app = bundle(&case.source(), &Spec::default());
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(app.join(change))
            .unwrap();
        file.write_all(b"tampered").unwrap();
        drop(file);
        let bytes = pack(&case.source());
        case.refused(case.run_bytes(&bytes), Reason::WrongTeam);
    }
}

#[test]
fn another_identifier_is_refused_for_the_bundle_and_for_the_worker() {
    let case = Case::new();
    let other_bundle = Spec {
        bundle_id: "ing.statecraft.other",
        ..Spec::default()
    };
    case.refused(
        case.run(&other_bundle, &case.policy()),
        Reason::WrongIdentifier,
    );

    // The worker signed under the bundle's identifier, and under the
    // name a build would give it by default.
    for worker_id in [BUNDLE_ID, "statecraft-host-worker"] {
        let case = Case::new();
        let other_worker = Spec {
            worker_id,
            ..Spec::default()
        };
        let refusal = case.refused(
            case.run(&other_worker, &case.policy()),
            Reason::WrongIdentifier,
        );
        assert!(refusal.detail.contains(WORKER_ID), "{refusal}");
    }
}

#[test]
fn an_equal_a_lower_and_a_pre_release_version_are_refused() {
    for (offered, running) in [
        ("0.5.0", "0.5.0"),
        ("0.4.1", "0.5.0"),
        ("0.5.1-rc.1", "0.5.0"),
        ("1.0.0-rc.1", "0.5.0"),
    ] {
        let case = Case::new();
        let mut policy = case.policy();
        policy.running_version = running.into();
        let spec = Spec {
            version: offered,
            ..Spec::default()
        };
        case.refused(case.run(&spec, &policy), Reason::NotNewer);
    }
}

#[test]
fn a_bundle_that_is_not_notarized_is_refused() {
    let case = Case::new();
    let mut policy = case.policy();
    policy.require_notarization = true;
    let refusal = case.refused(case.run(&Spec::default(), &policy), Reason::NotNotarized);
    assert!(refusal.detail.contains("ticket"), "{refusal}");

    // A file where the ticket goes does not make it notarized.
    let case = Case::new();
    let app = bundle(&case.source(), &Spec::default());
    fs::write(app.join("Contents/CodeResources"), "not a ticket").unwrap();
    let bytes = pack(&case.source());
    let mut policy = case.policy();
    policy.require_notarization = true;
    let result = verify(&case.write(&bytes), &case.key.sign(&bytes), &policy);
    case.refused(result, Reason::NotNotarized);
}

/// A tar header written field by field, so that it can hold what a
/// well-behaved writer refuses to produce.
fn raw_entry(path: &str, kind: tar::EntryType, link: Option<&str>, data: &[u8]) -> Vec<u8> {
    let mut header = tar::Header::new_ustar();
    {
        let old = header.as_old_mut();
        old.name[..path.len()].copy_from_slice(path.as_bytes());
        if let Some(link) = link {
            old.linkname[..link.len()].copy_from_slice(link.as_bytes());
        }
    }
    header.set_entry_type(kind);
    header.set_mode(0o644);
    header.set_size(data.len() as u64);
    header.set_cksum();
    let mut out = header.as_bytes().to_vec();
    out.extend_from_slice(data);
    out.resize(out.len().div_ceil(512) * 512, 0);
    out
}

fn gz(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    for entry in entries {
        encoder.write_all(entry).unwrap();
    }
    encoder.write_all(&[0u8; 1024]).unwrap();
    encoder.finish().unwrap()
}

fn dir(path: &str) -> Vec<u8> {
    raw_entry(path, tar::EntryType::Directory, None, b"")
}

fn file(path: &str) -> Vec<u8> {
    raw_entry(path, tar::EntryType::Regular, None, b"data")
}

#[test]
fn an_archive_that_could_leave_the_bundle_is_refused() {
    use tar::EntryType::{Fifo, Link, Symlink};
    let app = || dir("Statecraft.app/");
    let contents = || dir("Statecraft.app/Contents/");
    let cases: Vec<(&str, Vec<Vec<u8>>)> = vec![
        (
            "a path with ..",
            vec![app(), file("Statecraft.app/../escaped")],
        ),
        (
            "a path with .. deeper",
            vec![
                app(),
                contents(),
                file("Statecraft.app/Contents/../../escaped"),
            ],
        ),
        (
            "an absolute path",
            vec![app(), file("/tmp/update-verify-escaped")],
        ),
        ("a second top-level entry", vec![app(), file("Other.app")]),
        ("a file next to the bundle", vec![app(), file("README")]),
        (
            "a symlink leaving the bundle",
            vec![
                app(),
                raw_entry("Statecraft.app/out", Symlink, Some("../outside"), b""),
            ],
        ),
        (
            "an absolute symlink",
            vec![
                app(),
                raw_entry("Statecraft.app/etc", Symlink, Some("/etc"), b""),
            ],
        ),
        (
            "a symlink leaving through a detour",
            vec![
                app(),
                contents(),
                raw_entry(
                    "Statecraft.app/Contents/x",
                    Symlink,
                    Some("a/../../../x"),
                    b"",
                ),
            ],
        ),
        (
            "a file written through a symlink",
            vec![
                app(),
                contents(),
                raw_entry("Statecraft.app/Contents/link", Symlink, Some("."), b""),
                file("Statecraft.app/Contents/link/file"),
            ],
        ),
        (
            "a hard link",
            vec![
                app(),
                file("Statecraft.app/a"),
                raw_entry("Statecraft.app/b", Link, Some("Statecraft.app/a"), b""),
            ],
        ),
        (
            "a hard link to a file outside",
            vec![
                app(),
                raw_entry("Statecraft.app/passwd", Link, Some("/etc/passwd"), b""),
            ],
        ),
        (
            "a device or pipe",
            vec![app(), raw_entry("Statecraft.app/pipe", Fifo, None, b"")],
        ),
        (
            "the same file twice",
            vec![app(), file("Statecraft.app/a"), file("Statecraft.app/a")],
        ),
        ("the bundle as a file", vec![file("Statecraft.app")]),
        (
            "the bundle as a symlink",
            vec![raw_entry(
                "Statecraft.app",
                Symlink,
                Some("/Applications"),
                b"",
            )],
        ),
        ("no bundle", vec![]),
    ];
    for (name, entries) in cases {
        let case = Case::new();
        let refusal = case.refused(case.run_bytes(&gz(&entries)), Reason::BadArchive);
        assert!(!refusal.detail.is_empty(), "{name}");
        // Nothing was written outside the unpack root either.
        assert!(!case.tmp.path().join("escaped").exists(), "{name}");
        assert!(!case.tmp.path().join("updates/escaped").exists(), "{name}");
    }
    assert!(!Path::new("/tmp/update-verify-escaped").exists());

    // Not an archive at all, and one over the size limit.
    let case = Case::new();
    case.refused(case.run_bytes(b"not a gzip stream"), Reason::BadArchive);
    let case = Case::new();
    let bytes = gz(&[app()]);
    let mut policy = case.policy();
    policy.max_archive_bytes = bytes.len() as u64 - 1;
    case.refused(
        verify(&case.write(&bytes), &case.key.sign(&bytes), &policy),
        Reason::BadArchive,
    );
}

#[test]
fn a_bundle_without_a_worker_is_refused() {
    let case = Case::new();
    let app = bundle(
        &case.source(),
        &Spec {
            sign: false,
            ..Spec::default()
        },
    );
    fs::remove_file(app.join("Contents/MacOS/statecraft-host-worker")).unwrap();
    codesign(&["--force", "--sign", "-", "--identifier", BUNDLE_ID], &app);
    let bytes = pack(&case.source());
    case.refused(case.run_bytes(&bytes), Reason::BadArchive);
}

#[test]
fn a_missing_archive_is_an_io_refusal() {
    let case = Case::new();
    let result = verify(&case.tmp.path().join("absent.tar.gz"), "x", &case.policy());
    case.refused(result, Reason::Io);
}

/// The bundle the repository's own scripts build, sign ad hoc and pack
/// (`scripts/build-bundle.sh`, `sign-bundle.sh -`, `package-update.sh`)
/// is what the updater expects: one bundle, the worker under its own
/// identifier, nothing outside it. Runs when `STATECRAFT_BUILT_ARCHIVE`
/// names the archive; the delivery checks set it.
#[test]
fn the_bundle_the_scripts_build_has_the_shape_the_updater_expects() {
    let Some(archive) = std::env::var_os("STATECRAFT_BUILT_ARCHIVE") else {
        eprintln!("STATECRAFT_BUILT_ARCHIVE is not set: skipped");
        return;
    };
    let case = Case::new();
    let bytes = fs::read(&archive).unwrap();
    let mut policy = case.policy();
    policy.running_version = "0.0.0".into();
    let verified = verify(Path::new(&archive), &case.key.sign(&bytes), &policy)
        .unwrap_or_else(|refusal| panic!("{refusal}"));
    assert_eq!(verified.version, env!("CARGO_PKG_VERSION"));
    assert!(
        verified
            .bundle
            .join("Contents/Library/LaunchAgents/ing.statecraft.app.worker.plist")
            .is_file()
    );
    // Signed ad hoc, it is not what a host accepts: the team is missing.
    policy.authority = Authority::DeveloperId {
        team_id: "9U44T2AMMC".into(),
    };
    let refusal = verify(Path::new(&archive), &case.key.sign(&bytes), &policy).unwrap_err();
    assert_eq!(refusal.reason, Reason::WrongTeam);
}
