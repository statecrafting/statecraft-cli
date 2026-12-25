//! A passkey's assertion over an act, for tests that relay a granting act at
//! assurance `passkey`: an ES256 key made for this test process by the
//! system's `openssl`, kept nowhere, and the WebAuthn members a human-act
//! claim carries.

use base64::Engine;
use statecraft_envelope::cbor::encode;
use statecraft_envelope::passkey::{challenge, rp_id};
use statecraft_envelope::value::Value;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const CREDENTIAL: &[u8] = b"test-only-credential";

/// `openssl <args>` over `input`.
fn openssl(args: &[&str], input: &[u8]) -> Vec<u8> {
    let mut child = Command::new("openssl")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("openssl runs");
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "openssl {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// The process's key: its file and its public point, `x` then `y`.
fn key() -> &'static (tempfile::TempDir, PathBuf, Vec<u8>) {
    static KEY: OnceLock<(tempfile::TempDir, PathBuf, Vec<u8>)> = OnceLock::new();
    KEY.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key");
        let private = openssl(
            &["ecparam", "-name", "prime256v1", "-genkey", "-noout"],
            b"",
        );
        std::fs::write(&path, &private).unwrap();
        // The last 64 bytes of an uncompressed point's DER are the point.
        let public = openssl(&["ec", "-pubout", "-outform", "DER"], &private);
        let point = public[public.len() - 64..].to_vec();
        (dir, path, point)
    })
}

/// The `assertion` and `credential` members of the claim of the act `act`
/// confirmed at `cell`.
pub fn members(act: &[u8], cell: &str) -> [(&'static str, Value); 2] {
    members_flagged(act, cell, 0x05)
}

/// [`members`], the authenticator reporting `flags`.
pub fn members_flagged(act: &[u8], cell: &str, flags: u8) -> [(&'static str, Value); 2] {
    let (_, path, point) = key();
    let sha256 = |bytes: &[u8]| openssl(&["dgst", "-sha256", "-binary"], bytes);
    let client = serde_json::json!({
        "type": "webauthn.get",
        "challenge": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(challenge(act)),
        "origin": cell,
        "crossOrigin": false,
    })
    .to_string();
    // The relying party, then the flags (user presence 0x01, verification
    // 0x04), then a counter of zero, as a synced passkey reports.
    let mut authenticator = sha256(rp_id(cell).as_bytes());
    authenticator.extend([flags, 0, 0, 0, 0]);
    let mut signed = authenticator.clone();
    signed.extend(sha256(client.as_bytes()));
    let signature = openssl(
        &["dgst", "-sha256", "-sign", path.to_str().unwrap()],
        &signed,
    );
    let bytes = |b: &[u8]| Value::Bytes(b.to_vec());
    let map = |members: Vec<(&str, Value)>| {
        members
            .into_iter()
            .fold(Value::map(), |m, (k, v)| m.with(k, v).unwrap())
    };
    [
        (
            "assertion",
            map(vec![
                ("credential_id", bytes(CREDENTIAL)),
                ("authenticator_data", bytes(&authenticator)),
                ("client_data_json", bytes(client.as_bytes())),
                ("signature", bytes(&signature)),
            ]),
        ),
        (
            "credential",
            map(vec![
                ("id", bytes(CREDENTIAL)),
                ("cose_key", bytes(&cose(point))),
            ]),
        ),
    ]
}

/// The COSE key of an ES256 point: `{1: 2, 3: -7, -1: 1, -2: x, -3: y}`.
fn cose(point: &[u8]) -> Vec<u8> {
    let coordinate = |b: &[u8]| encode(&Value::Bytes(b.to_vec()));
    let mut out = vec![0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21];
    out.extend(coordinate(&point[..32]));
    out.push(0x22);
    out.extend(coordinate(&point[32..]));
    out
}
