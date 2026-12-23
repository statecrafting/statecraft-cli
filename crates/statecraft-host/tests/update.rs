//! Spec 121 section 3.8: the channel fetch, staging and apply, against a
//! scripted channel and a scripted verifier, so the order of the checks and
//! the swap are shown on every platform. The verifier itself is
//! `statecraft-update-verify`'s, tested there.

#![cfg(unix)]

use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::update::{
    self, Applying, Approval, Busy, Channel, ChannelError, Hop, Hosts, Report, Updater,
};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use update_verify::{Reason, Refusal, Verified};

const HOST: &str = "0b5c3f1e-8a7d-4c2e-9f10-1234567890ab";
const RELEASE: &str = "0f0e0d0c0b0a090807060504030201000f0e0d0c0b0a09080706050403020100";

fn host_dir() -> (tempfile::TempDir, HostDir) {
    let t = tempfile::tempdir().unwrap();
    let dir = HostDir::new(t.path().join("host"));
    dir.ensure().unwrap();
    (t, dir)
}

const ARCHIVE: &[u8] = b"archive bytes";

fn digest(bytes: &[u8]) -> String {
    let t = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(t.path(), bytes).unwrap();
    update_verify::sha256_file(t.path()).unwrap()
}

/// A channel that serves one manifest, its archive and the archive's
/// signature, and records what was asked.
struct Scripted {
    manifest: Result<Value, ChannelError>,
    archive: Vec<u8>,
    asked: RefCell<Vec<String>>,
}

impl Scripted {
    fn offering(version: &str) -> Scripted {
        Scripted {
            manifest: Ok(json!({
                "version": version,
                "release": RELEASE,
                "archive": "Statecraft.app.tar.gz",
                "sha256": digest(ARCHIVE),
            })),
            archive: ARCHIVE.to_vec(),
            asked: RefCell::new(Vec::new()),
        }
    }
}

impl Channel for Scripted {
    fn get(&self, address: &str, _limit: u64) -> Result<Vec<u8>, ChannelError> {
        self.asked.borrow_mut().push(address.into());
        if address == update::MANIFEST_URL {
            self.manifest
                .clone()
                .map(|v| serde_json::to_vec(&v).unwrap())
        } else if address.ends_with(".sig") {
            Ok(b"sig".to_vec())
        } else {
            Ok(self.archive.clone())
        }
    }
}

/// A verifier that unpacks a bundle marked `new` with `version`, or refuses.
fn verifier(
    version: &'static str,
    refuse: Option<Reason>,
) -> impl Fn(&Path, &str, &Path) -> Result<Verified, Refusal> {
    move |archive, signature, root| {
        assert_eq!(signature, "sig");
        if let Some(reason) = refuse {
            return Err(Refusal {
                reason,
                detail: "scripted".into(),
            });
        }
        let unpacked = root.join(format!("unpack-{}", std::process::id()));
        let bundle = unpacked.join("Statecraft.app");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(bundle.join("mark"), "new").unwrap();
        Ok(Verified {
            version: version.into(),
            sha256: update_verify::sha256_file(archive).unwrap(),
            unpacked,
            bundle,
        })
    }
}

/// An installed bundle marked `old`, in a directory of the test's own.
fn installed(t: &tempfile::TempDir) -> PathBuf {
    let bundle = t.path().join("Applications/Statecraft.app");
    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::write(bundle.join("mark"), "old").unwrap();
    bundle
}

fn mark(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join("mark")).ok()
}

fn approval(version: &str, release: &str, hosts: Hosts) -> Approval {
    Approval {
        release: release.into(),
        version: version.into(),
        hosts,
    }
}

#[test]
fn only_the_channels_hosts_over_https_are_asked() {
    assert_eq!(update::check_url(update::MANIFEST_URL), Ok(()));
    assert_eq!(update::check_url(&update::archive_url("0.5.1")), Ok(()));
    assert_eq!(
        update::check_url("https://release-assets.githubusercontent.com/a/1?sig=y"),
        Ok(())
    );
    for bad in [
        "http://github.com/x",
        "https://github.com.evil.example/x",
        "https://evilgithub.com/x",
        "https://objects.githubusercontent.com/x",
        "https://github.com:8443/x",
        "https://user@github.com/x",
        "https://127.0.0.1/x",
        "file:///etc/passwd",
        "/relative",
        "",
    ] {
        assert!(update::check_url(bad).is_err(), "{bad}");
    }
    assert_eq!(
        update::archive_url("0.5.1"),
        "https://github.com/statecrafting/statecraft-cli/releases/download/v0.5.1/Statecraft.app.tar.gz"
    );
    assert_eq!(update::check_url(&update::signature_url("0.5.1")), Ok(()));
    assert_eq!(update::CHECK_SECS, 21_600);
}

#[test]
fn redirects_are_followed_only_inside_the_channel() {
    let start = "https://github.com/a";
    let assets = "https://release-assets.githubusercontent.com/b";
    let run = |script: &[(&str, &str)], limit: u64| {
        let asked = RefCell::new(Vec::new());
        let r = update::fetch(start, limit, &|at| {
            asked.borrow_mut().push(at.to_string());
            Ok(match script.iter().find(|(from, _)| *from == at) {
                Some((_, to)) => Hop::Redirect((*to).into()),
                None => Hop::Body(Box::new(&b"the body"[..])),
            })
        });
        (r, asked.into_inner())
    };
    let (r, asked) = run(&[(start, assets)], 100);
    assert_eq!(r, Ok(b"the body".to_vec()));
    assert_eq!(asked, [start, assets]);
    let (r, asked) = run(&[(start, "https://example.com/x")], 100);
    assert!(matches!(r, Err(ChannelError::Refused(_))));
    assert_eq!(asked, [start]);
    let (r, asked) = run(&[(start, start)], 100);
    assert!(matches!(r, Err(ChannelError::Refused(_))));
    assert_eq!(asked.len(), update::MAX_REDIRECTS + 1);
    assert!(run(&[], 7).0.is_err());
}

#[test]
fn a_newer_verified_release_is_staged_with_its_release_revision() {
    let (t, dir) = host_dir();
    let channel = Scripted::offering("0.3.0");
    let verify = verifier("0.3.0", None);
    let u = Updater {
        dir: &dir,
        running_version: "0.2.0",
        channel: &channel,
        verify: &verify,
        installed: Some(installed(&t)),
    };
    assert_eq!(
        update::report(&dir),
        json!({ "staged": "none", "last": "none" })
    );
    u.check(1000);
    let r = update::report(&dir);
    assert_eq!(r["staged"]["version"], "0.3.0");
    assert_eq!(r["staged"]["release"], RELEASE);
    assert_eq!(r["staged"]["verifiedAt"], 1000);
    assert_eq!(r["staged"]["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(r["last"], "none");
    // A second check of the same offer downloads nothing again.
    u.check(2000);
    assert_eq!(
        channel.asked.borrow().as_slice(),
        [
            update::MANIFEST_URL,
            &update::archive_url("0.3.0"),
            &update::signature_url("0.3.0"),
            update::MANIFEST_URL
        ]
    );
    assert_eq!(update::report(&dir)["staged"]["verifiedAt"], 1000);
}

#[test]
fn what_the_channel_offers_and_the_host_will_not_take_is_refused_by_its_reason() {
    let (t, dir) = host_dir();
    let staged = |channel: &Scripted, verify: &update::Verify<'_>| {
        Updater {
            dir: &dir,
            running_version: "0.2.0",
            channel,
            verify,
            installed: Some(installed(&t)),
        }
        .check(5);
        update::report(&dir)["staged"].clone()
    };
    // Not newer: nothing staged and nothing refused.
    assert_eq!(
        staged(&Scripted::offering("0.2.0"), &verifier("0.2.0", None)),
        "none"
    );
    // Another team, not notarized: refused, nothing staged.
    for (reason, word) in [
        (Reason::WrongTeam, "wrong-team"),
        (Reason::NotNotarized, "not-notarized"),
        (Reason::BadSignature, "bad-signature"),
    ] {
        assert_eq!(
            staged(
                &Scripted::offering("0.3.0"),
                &verifier("0.3.0", Some(reason))
            ),
            json!({ "refused": word })
        );
    }
    // A download that is not the archive the manifest names, another
    // archive name, a bundle of another version than
    // the manifest names.
    let mut swapped = Scripted::offering("0.3.0");
    swapped.archive = b"other bytes".to_vec();
    assert_eq!(
        staged(&swapped, &verifier("0.3.0", None)),
        json!({ "refused": "channel" })
    );
    let mut elsewhere = Scripted::offering("0.3.0");
    elsewhere.manifest.as_mut().unwrap()["archive"] = json!("Other.tar.gz");
    assert_eq!(
        staged(&elsewhere, &verifier("0.3.0", None)),
        json!({ "refused": "channel" })
    );
    assert_eq!(
        staged(&Scripted::offering("0.3.0"), &verifier("0.4.0", None)),
        json!({ "refused": "channel" })
    );
    // An unreachable channel changes nothing.
    let mut down = Scripted::offering("0.3.0");
    down.manifest = Err(ChannelError::Unreachable("down".into()));
    assert_eq!(
        staged(&down, &verifier("0.3.0", None)),
        json!({ "refused": "channel" })
    );
}

/// Spec 185 section 3.1: a release is the platform's `RevisionId`. Any other
/// form, a commit id first, is refused before its archive is asked for.
#[test]
fn a_release_that_is_no_revision_id_is_refused_and_no_archive_is_fetched() {
    let offer = |release: &str| {
        let (t, dir) = host_dir();
        let mut channel = Scripted::offering("0.3.0");
        channel.manifest.as_mut().unwrap()["release"] = json!(release);
        Updater {
            dir: &dir,
            running_version: "0.2.0",
            channel: &channel,
            verify: &verifier("0.3.0", None),
            installed: Some(installed(&t)),
        }
        .check(5);
        (update::report(&dir)["staged"].clone(), channel.asked.take())
    };
    for release in [
        "",
        &RELEASE[..40],
        &RELEASE[..63],
        &format!("{RELEASE}0"),
        &RELEASE.to_uppercase(),
        &format!("sha256:{}", &RELEASE[7..]),
        &format!("g{}", &RELEASE[1..]),
    ] {
        let (report, asked) = offer(release);
        assert_eq!(report, json!({ "refused": "channel" }), "{release:?}");
        assert_eq!(asked, [update::MANIFEST_URL], "{release:?}");
    }
    let (report, asked) = offer(RELEASE);
    assert_eq!(report["release"], RELEASE);
    assert_eq!(asked.len(), 3);
}

#[test]
fn the_compiled_in_policy_refuses_every_archive_until_the_release_key_exists() {
    let (t, dir) = host_dir();
    let verify = update::verify_real("0.2.0");
    Updater {
        dir: &dir,
        running_version: "0.2.0",
        channel: &Scripted::offering("0.3.0"),
        verify: &verify,
        installed: Some(installed(&t)),
    }
    .check(5);
    assert_eq!(
        update::report(&dir)["staged"],
        json!({ "refused": "bad-signature" })
    );
}

#[test]
fn an_apply_is_refused_in_the_order_of_rule_4_and_nothing_is_swapped() {
    let (t, dir) = host_dir();
    let channel = Scripted::offering("0.3.0");
    let verify = verifier("0.3.0", None);
    let bundle = installed(&t);
    let u = Updater {
        dir: &dir,
        running_version: "0.2.0",
        channel: &channel,
        verify: &verify,
        installed: Some(bundle.clone()),
    };
    let named = Hosts::Listed(vec![HOST.into()]);
    let refused = |w: &str| Applying::Refused(w.into());
    // Nothing staged yet.
    assert_eq!(
        u.apply(
            &approval("0.3.0", RELEASE, Hosts::All),
            HOST,
            Busy::default(),
            9
        ),
        refused("nothing-staged")
    );
    u.check(5);
    let other = Hosts::Listed(vec!["1d2e3f40-5a6b-4c7d-8e9f-0a1b2c3d4e5f".into()]);
    for (a, busy, want) in [
        (
            approval("0.3.0", RELEASE, other),
            Busy::default(),
            "host-not-named",
        ),
        (
            approval("0.3.1", RELEASE, named.clone()),
            Busy::default(),
            "nothing-staged",
        ),
        (
            approval("0.3.0", "another", named.clone()),
            Busy::default(),
            "release-mismatch",
        ),
        (
            approval("0.3.0", RELEASE, named.clone()),
            Busy {
                questions_open: true,
                runs_live: false,
            },
            "questions-open",
        ),
        (
            approval("0.3.0", RELEASE, named.clone()),
            Busy {
                questions_open: false,
                runs_live: true,
            },
            "runs-live",
        ),
    ] {
        assert_eq!(u.apply(&a, HOST, busy, 9), refused(want), "{want}");
        assert_eq!(mark(&bundle).as_deref(), Some("old"), "{want}");
    }
    // A development build is not in a bundle and never updates itself.
    let dev = Updater {
        installed: None,
        ..u
    };
    assert_eq!(
        dev.apply(
            &approval("0.3.0", RELEASE, Hosts::All),
            HOST,
            Busy::default(),
            9
        ),
        refused("not-installed-from-bundle")
    );
    assert_eq!(mark(&bundle).as_deref(), Some("old"));
    assert!(matches!(update::staged(&dir), Some(Report::Staged(_))));
}

#[test]
fn an_approved_apply_swaps_by_two_renames_and_keeps_the_previous_bundle() {
    let (t, dir) = host_dir();
    let channel = Scripted::offering("0.3.0");
    let verify = verifier("0.3.0", None);
    let bundle = installed(&t);
    let u = Updater {
        dir: &dir,
        running_version: "0.2.0",
        channel: &channel,
        verify: &verify,
        installed: Some(bundle.clone()),
    };
    u.check(5);
    let got = u.apply(
        &approval("0.3.0", RELEASE, Hosts::Listed(vec![HOST.into()])),
        HOST,
        Busy::default(),
        77,
    );
    let Applying::Applied(applied) = got else {
        panic!("{got:?}")
    };
    assert_eq!(
        (applied.from.as_str(), applied.to.as_str(), applied.at),
        ("0.2.0", "0.3.0", 77)
    );
    assert_eq!(mark(&bundle).as_deref(), Some("new"));
    let previous = dir.file("updates/previous/Statecraft.app");
    assert_eq!(mark(&previous).as_deref(), Some("old"));
    let r = update::report(&dir);
    assert_eq!(r["staged"], "none");
    assert_eq!(r["last"]["to"], "0.3.0");
    assert_eq!(r["last"]["release"], RELEASE);
}

#[test]
fn a_swap_that_fails_half_way_is_undone() {
    let t = tempfile::tempdir().unwrap();
    let installed = t.path().join("a/Statecraft.app");
    let previous = t.path().join("p/Statecraft.app");
    let new = t.path().join("s/Statecraft.app");
    for (d, m) in [(&installed, "old"), (&new, "new")] {
        std::fs::create_dir_all(d).unwrap();
        std::fs::write(d.join("mark"), m).unwrap();
    }
    std::fs::create_dir_all(previous.parent().unwrap()).unwrap();
    let calls = std::cell::Cell::new(0);
    let failing = |a: &Path, b: &Path| {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            return Err(std::io::Error::other("no"));
        }
        std::fs::rename(a, b)
    };
    assert!(update::swap(&installed, &previous, &new, &failing).is_err());
    assert_eq!(calls.get(), 3);
    assert_eq!(mark(&installed).as_deref(), Some("old"));
    assert_eq!(mark(&new).as_deref(), Some("new"));
    assert!(!previous.exists());
}

#[test]
fn the_bundle_is_found_only_from_its_contents_macos() {
    let t = tempfile::tempdir().unwrap();
    let bundle = t.path().join("Statecraft.app");
    let exe = bundle.join("Contents/MacOS/statecraft-cli");
    std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
    std::fs::write(&exe, "x").unwrap();
    assert_eq!(
        update::bundle_of(&exe),
        Some(bundle.canonicalize().unwrap())
    );
    let loose = t.path().join("bin/statecraft-cli");
    std::fs::create_dir_all(loose.parent().unwrap()).unwrap();
    std::fs::write(&loose, "x").unwrap();
    assert_eq!(update::bundle_of(&loose), None);
    let other = t.path().join("Other.app/Contents/MacOS/statecraft-cli");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, "x").unwrap();
    assert_eq!(update::bundle_of(&other), None);
}

#[test]
fn a_host_state_it_cannot_read_counts_as_busy() {
    assert_eq!(
        Busy::of(&json!({ "questions": [], "attempts": [] })),
        Busy::default()
    );
    assert_eq!(
        Busy::of(&json!({ "questions": [{ "id": "q" }], "attempts": { "absent": "verb-failed" } })),
        Busy {
            questions_open: true,
            runs_live: true
        }
    );
}
