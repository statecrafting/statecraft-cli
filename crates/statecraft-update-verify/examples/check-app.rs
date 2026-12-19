//! Says which checks an app bundle on disk passes:
//!
//!   cargo run -p update-verify --example check-app -- <bundle> <team id> <identifier>
//!
//! Prints one line per check and exits 1 when one fails. Nothing is
//! accepted or installed by this: it is for looking.

use std::path::Path;
use std::process::ExitCode;

use update_verify::Authority;
use update_verify::installed::{check_code, check_notarized};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [bundle, team_id, identifier] = args.as_slice() else {
        eprintln!("usage: check-app <bundle> <team id> <identifier>");
        return ExitCode::from(2);
    };
    let bundle = Path::new(bundle);
    let authority = Authority::DeveloperId {
        team_id: team_id.clone(),
    };
    let mut failed = false;
    let mut report = |name: &str, result: Result<(), update_verify::Refusal>| match result {
        Ok(()) => println!("{name}: ok"),
        Err(refusal) => {
            println!("{name}: {refusal}");
            failed = true;
        }
    };
    report("code", check_code(bundle, &authority, identifier, true));
    report("notarized", check_notarized(bundle));
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
