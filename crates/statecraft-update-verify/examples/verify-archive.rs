//! Runs the same verification a host runs, on an updater archive:
//!
//!   cargo run -p update-verify --example verify-archive -- \
//!     <archive> <signature file> <public key> <team id> <running version>
//!
//! The release workflow runs this on the archive it has just built, with
//! the real team and the committed public key: a release its own
//! verifier refuses is not published. Prints the verified version and
//! the archive's SHA-256; exits 1 with the refusal otherwise.

use std::path::Path;
use std::process::ExitCode;

use update_verify::{Authority, Policy, verify};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [archive, signature, public_key, team_id, running] = args.as_slice() else {
        eprintln!(
            "usage: verify-archive <archive> <signature file> <public key> <team id> <running version>"
        );
        return ExitCode::from(2);
    };
    let signature = match std::fs::read_to_string(signature) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read {signature}: {error}");
            return ExitCode::from(2);
        }
    };
    let unpack_root = match tempdir() {
        Ok(dir) => dir,
        Err(error) => {
            eprintln!("cannot make a temporary directory: {error}");
            return ExitCode::from(2);
        }
    };
    let policy = Policy {
        authority: Authority::DeveloperId {
            team_id: team_id.clone(),
        },
        bundle_id: "ing.statecraft.app".into(),
        worker_id: "ing.statecraft.app.worker".into(),
        public_key: public_key.clone(),
        running_version: running.clone(),
        require_notarization: true,
        unpack_root: unpack_root.clone(),
        max_archive_bytes: 200 * 1024 * 1024,
    };
    let result = verify(Path::new(archive), &signature, &policy);
    let _ = std::fs::remove_dir_all(&unpack_root);
    match result {
        Ok(verified) => {
            println!("version {}", verified.version);
            println!("sha256 {}", verified.sha256);
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            eprintln!("refused: {refusal}");
            ExitCode::FAILURE
        }
    }
}

fn tempdir() -> std::io::Result<std::path::PathBuf> {
    let dir = std::env::temp_dir().join(format!("update-verify-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}
