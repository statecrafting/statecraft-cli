//! Spec 224 sections 3.1 and 3.2 through the built binary: the two secrets of a
//! machine that is to decide, and the `delegate identity` verbs.
//!
//! Every key is made by the verb in a temporary directory that stands in for
//! the user's home, and every client secret is this file's. None is a real one.
#![cfg(unix)]

#[path = "support/json_naming.rs"]
mod json_naming;

use std::io::Write;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};
use statecraft_envelope::sign::Signer;

const CLIENT: &str = "deciding-machine.1";
const SECRET: &str = "a-clients-secret-0123456789";

struct Host {
    dir: tempfile::TempDir,
}

impl Host {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Host { dir }
    }

    /// A host that holds the identity of [`CLIENT`], and what `init` said.
    fn with_identity() -> (Self, Value) {
        let host = Host::new();
        let (code, report, _) = host.init(CLIENT, SECRET);
        assert_eq!(code, 0, "{report}");
        (host, report)
    }

    fn host_dir(&self) -> PathBuf {
        self.dir.path().join(".statecraft-host")
    }

    fn files(&self) -> PathBuf {
        self.host_dir().join("delegate")
    }

    fn secret(&self) -> PathBuf {
        self.files().join(format!("{CLIENT}.secret"))
    }

    fn seed(&self) -> PathBuf {
        self.files().join(format!("{CLIENT}.seed"))
    }

    fn run(&self, args: &[&str], input: &str) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .current_dir(self.dir.path())
            .env("HOME", self.dir.path())
            .env("STATECRAFT_HOME", self.dir.path().join("product-home"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // A verb that refuses its arguments reads no input.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        child.wait_with_output().unwrap()
    }

    /// The exit, the report and the whole output of a `delegate identity` verb.
    fn identity(&self, args: &[&str], input: &str) -> (i32, Value, String) {
        let args = [&["delegate", "identity"], args, &["--json"]].concat();
        let out = self.run(&args, input);
        let all = String::from_utf8([out.stdout.clone(), out.stderr].concat()).unwrap();
        let answer: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        json_naming::assert_conforms(&answer);
        (out.status.code().unwrap(), answer["report"].clone(), all)
    }

    fn init(&self, client: &str, secret: &str) -> (i32, Value, String) {
        self.identity(&["init", "--client", client], secret)
    }

    fn show(&self) -> (i32, Value, String) {
        self.identity(&["show"], "")
    }

    /// Every file below the user's home, with its bytes.
    fn everything(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let (mut found, mut stack) = (Vec::new(), vec![self.dir.path().to_path_buf()]);
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if entry.file_type().unwrap().is_dir() {
                    stack.push(path);
                } else {
                    let bytes = std::fs::read(&path).unwrap_or_default();
                    found.push((path, bytes));
                }
            }
        }
        found.sort();
        found
    }
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().mode() & 0o7777
}

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// R-2: each secret is in a file of its own, for its owner alone, and the
/// answer is the public half of the key in the file.
#[test]
fn init_keeps_the_secret_and_makes_the_key() {
    let (host, report) = Host::with_identity();
    assert_eq!(mode(&host.files()), 0o700);
    assert_eq!((mode(&host.secret()), mode(&host.seed())), (0o600, 0o600));
    let kept = std::fs::read_to_string(host.secret()).unwrap();
    assert_eq!(kept, format!("{SECRET}\n"));
    let seed = std::fs::read_to_string(host.seed()).unwrap();
    let seed: [u8; 32] = hex::decode(seed.trim_end()).unwrap().try_into().unwrap();
    let public = Signer::from_seed(&seed).public();
    assert_eq!(
        report,
        json!({
            "client": CLIENT,
            "publicKey": hex::encode(public.0),
            "keyId": public.id().0.to_hex(),
            "decides": false,
        })
    );
    // `show` says the same, and that both files are usable.
    let (code, shown, _) = host.show();
    assert_eq!((code, &shown["usable"]), (0, &json!(true)), "{shown}");
    let shown = &shown["identities"][0];
    for member in ["client", "publicKey", "keyId", "decides"] {
        assert_eq!(shown[member], report[member], "{member}");
    }
    for part in ["signingKey", "clientSecret"] {
        assert_eq!(shown[part], json!({"usable": true, "reason": null}));
    }
    for args in [
        &["delegate", "identity", "show"][..],
        &["--help", "delegate"],
    ] {
        let text = host.run(args, "").stdout;
        let text = String::from_utf8(text).unwrap();
        assert!(text.contains("key decides nothing yet"), "{text}");
    }
}

/// R-2: neither secret is in an output, or in any other file, whatever state
/// the two files are in.
#[test]
fn neither_secret_is_said_or_written_elsewhere() {
    let host = Host::new();
    let mut said = host.init(CLIENT, &format!("{SECRET}\r\n")).2;
    let seed = std::fs::read_to_string(host.seed()).unwrap();
    let seed = seed.trim_end();
    said += &host.show().2;
    said += &host.init(CLIENT, SECRET).2;
    for (path, bytes) in host.everything() {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert_eq!(text.contains(SECRET), path == host.secret(), "{path:?}");
        assert_eq!(text.contains(seed), path == host.seed(), "{path:?}");
    }
    // Files that do not read are named, and not by what they hold.
    std::fs::write(host.secret(), format!("{SECRET}\n{SECRET}\n")).unwrap();
    std::fs::write(host.seed(), format!("{seed}0\n")).unwrap();
    let (code, _, text) = host.show();
    assert_eq!(code, 1, "{text}");
    said += &text;
    said += &host.identity(&["remove"], "").2;
    // One that is given as an argument is refused and not repeated.
    said += &host
        .identity(&["init", "--client", CLIENT, "--secret"], SECRET)
        .2;
    assert!(!said.contains(SECRET) && !said.contains(seed), "{said}");
}

/// The id is a file's name: what is no plain one is refused as an argument, and
/// nothing is created.
#[test]
fn a_client_id_is_a_plain_file_name() {
    let host = Host::new();
    let long = "a".repeat(129);
    for id in [
        "", "a", "..", ".a", "-a", "_a", "a/b", "../a", "Machine", "a b", "a\n", "m\u{e4}", &long,
    ] {
        let (code, _, said) = host.init(id, SECRET);
        assert_eq!(code, 3, "{id:?}: {said}");
    }
    assert_eq!(host.identity(&["init"], SECRET).0, 3);
    assert_eq!(host.everything(), []);
    for id in ["a1", "0.a_b-c", &"a".repeat(128)] {
        let host = Host::new();
        assert_eq!(host.init(id, SECRET).0, 0, "{id}");
        assert_eq!(host.show().1["identities"][0]["client"], id);
    }
}

/// What is no secret on standard input leaves nothing behind.
#[test]
fn an_unusable_secret_is_refused() {
    let host = Host::new();
    let (longest, longer) = ("s".repeat(1024), "s".repeat(1025));
    for given in [
        "",
        "\n",
        "two words",
        "two\nlines\n",
        "a\u{7}b",
        "\u{e4}",
        &longer,
    ] {
        let (code, _, said) = host.init(CLIENT, given);
        assert_eq!(code, 2, "{given:?}: {said}");
        assert!(
            said.contains("the client secret on standard input"),
            "{said}"
        );
    }
    assert_eq!(host.everything(), []);
    assert_eq!(host.init(CLIENT, &longest).0, 0);
    assert_eq!(host.show().0, 0);
}

/// An identity is never written over, this client's or another's.
#[test]
fn a_second_identity_is_refused_until_the_first_is_removed() {
    let (host, first) = Host::with_identity();
    let before = host.everything();
    for client in [CLIENT, "another"] {
        let (code, _, said) = host.init(client, "another-secret");
        assert_eq!(code, 2, "{said}");
        assert!(said.contains(CLIENT), "{said}");
    }
    assert_eq!(host.everything(), before);

    // Another file of the machine's is not an identity, and it stays.
    let other = host.files().join("decide.lock");
    std::fs::write(&other, "").unwrap();
    let (code, report, said) = host.identity(&["remove"], "");
    assert_eq!(code, 0, "{said}");
    assert_eq!(report["removed"].as_array().unwrap().len(), 2);
    assert_eq!(report["grantEnded"], false);
    assert!(
        said.contains("ends no grant") && said.contains("revokes it"),
        "{said}"
    );
    assert_eq!(host.everything(), [(other, vec![])]);
    let (code, report, _) = host.show();
    assert_eq!((code, report), (0, json!({"identities": []})));
    assert_eq!(host.identity(&["remove"], "").0, 0);

    // The next one has a key of its own.
    let (_, second, _) = host.init(CLIENT, SECRET);
    assert_ne!(second["publicKey"], first["publicKey"]);
}

/// Section 3.2: a link, another kind of file, one with a second name or one
/// that others can read is not used.
#[test]
fn a_file_that_others_reach_is_not_usable() {
    type Spoil = fn(&Path, &Path);
    let cases: [(&str, Spoil); 6] = [
        ("by others", |file, _| set_mode(file, 0o640)),
        ("by others", |file, _| set_mode(file, 0o602)),
        ("hard linked", |file, beside| {
            std::fs::hard_link(file, beside).unwrap()
        }),
        ("", |file, beside| {
            std::fs::rename(file, beside).unwrap();
            symlink(beside, file).unwrap();
        }),
        ("not a regular file", |file, _| {
            std::fs::remove_file(file).unwrap();
            std::fs::create_dir(file).unwrap();
        }),
        ("not found", |file, _| std::fs::remove_file(file).unwrap()),
    ];
    for (why, spoil) in cases {
        for (part, other) in [
            ("signingKey", "clientSecret"),
            ("clientSecret", "signingKey"),
        ] {
            let (host, _) = Host::with_identity();
            let file = if part == "signingKey" {
                host.seed()
            } else {
                host.secret()
            };
            spoil(&file, &host.dir.path().join("beside"));
            let (code, report, said) = host.show();
            assert_eq!(code, 1, "{part}: {said}");
            assert_eq!(report["usable"], false);
            let shown = &report["identities"][0];
            assert_eq!(shown[part]["usable"], false, "{part}: {said}");
            assert!(
                shown[part]["reason"].as_str().unwrap().contains(why),
                "{said}"
            );
            assert_eq!(shown[other]["usable"], true, "{part}: {said}");
            let known = shown["publicKey"].is_string();
            assert_eq!(known, part == "clientSecret", "{said}");
        }
    }
    // A directory that others can enter governs nothing below it.
    for outer in [true, false] {
        let (host, _) = Host::with_identity();
        set_mode(&if outer { host.host_dir() } else { host.files() }, 0o750);
        let (code, report, said) = host.show();
        assert_eq!(code, 1, "{said}");
        assert!(report["identities"][0]["publicKey"].is_null(), "{said}");
        host.identity(&["remove"], "");
        assert_eq!(host.init(CLIENT, SECRET).0, 2);
        assert_eq!(host.everything(), []);
    }
}

/// The signing key is never the host's, the one in use or one it had.
#[test]
fn the_hosts_own_key_is_not_usable() {
    let (host, _) = Host::with_identity();
    let init = host.run(&["host", "key", "init"], "");
    assert_eq!(init.status.code(), Some(0), "{init:?}");
    assert_eq!(host.show().0, 0);
    let keys = host.host_dir().join("keys");
    let current = std::fs::read_to_string(keys.join("current")).unwrap();
    std::fs::copy(
        keys.join(format!("{}.seed", current.trim_end())),
        host.seed(),
    )
    .unwrap();
    for rotate in [false, true] {
        if rotate {
            let out = host.run(&["host", "key", "rotate"], "");
            assert_eq!(out.status.code(), Some(0), "{out:?}");
        }
        let (code, report, said) = host.show();
        assert_eq!(code, 1, "{said}");
        let reason = &report["identities"][0]["signingKey"]["reason"];
        let reason = reason.as_str().unwrap();
        assert!(reason.starts_with("delegate-key-is-host-key: "), "{said}");
    }
}

/// Half an identity is removed too, and no link is followed to another place.
#[test]
fn remove_deletes_what_is_there_and_nothing_beside_it() {
    let (host, _) = Host::with_identity();
    std::fs::remove_file(host.secret()).unwrap();
    assert_eq!(host.identity(&["remove"], "").0, 0);
    assert_eq!(host.everything(), []);

    let (host, _) = Host::with_identity();
    let elsewhere = host.dir.path().join("elsewhere");
    std::fs::rename(host.files(), &elsewhere).unwrap();
    symlink(&elsewhere, host.files()).unwrap();
    assert_eq!(host.identity(&["remove"], "").0, 2);
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 2);
}
