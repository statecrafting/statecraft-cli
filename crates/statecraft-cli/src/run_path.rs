//! The run-path section of `doctor` (spec 094 section 3.5): the host facts
//! every run depends on, each checked once and reported as `present`,
//! `absent`, `refused` or `unknown`. Every check here leaves nothing behind
//! and repairs nothing; the bind, the home probe and the self-test are
//! undone before the report is rendered.

use crate::adapters::{RunPathProbe, VersionQuery};
use statecraft_adapter::manifest::Qualification;
use statecraft_environment::doctor::{FactState, RunPath, RunPathFact};
use std::path::Path;

fn fact(name: &str, state: FactState, detail: impl Into<String>) -> RunPathFact {
    RunPathFact {
        fact: name.to_string(),
        state,
        detail: detail.into(),
    }
}

/// The seven facts, in the order spec 094 section 3.5's table names them.
pub fn facts(home: &Path, probed: &RunPathProbe) -> RunPath {
    let adapter = statecraft_adapter_claude_code::environment::HARNESS;
    let executable = match &probed.executable {
        Some(path) => fact(
            "adapterExecutable",
            FactState::Present,
            path.display().to_string(),
        ),
        None => fact(
            "adapterExecutable",
            FactState::Absent,
            format!("the {adapter} adapter's executable does not resolve on the constructed PATH"),
        ),
    };
    // Spec 147 section 3.2: `refused` says the provider did not start.
    let version = match &probed.version {
        VersionQuery::Answered(Some(v)) => fact("adapterVersion", FactState::Present, v.clone()),
        VersionQuery::Answered(None) => fact(
            "adapterVersion",
            FactState::Absent,
            "the version query answered and reported no version",
        ),
        VersionQuery::Refused(why) => fact("adapterVersion", FactState::Refused, why.clone()),
        VersionQuery::NotAsked(why) => fact("adapterVersion", FactState::Unknown, why.clone()),
    };
    let qualification = match &probed.version {
        VersionQuery::Answered(Some(v)) => match probed.probe.qualification() {
            Qualification::Qualified => fact(
                "qualification",
                FactState::Present,
                format!("a qualification record names {adapter} and provider version {v}"),
            ),
            Qualification::Unqualified => fact(
                "qualification",
                FactState::Absent,
                format!(
                    "no qualification record names {adapter} and provider version {v}; \
                     `provider qualify` writes one after a passing comparison"
                ),
            ),
        },
        _ => fact(
            "qualification",
            FactState::Unknown,
            "the provider version is not known, so no record can be matched to it",
        ),
    };
    let layout = statecraft_home::home::Layout::new(home);
    // Spec 042: presence only. The value is never read into this process.
    let token = if statecraft_home::provider_token::present(home) {
        fact(
            "providerToken",
            FactState::Present,
            layout.provider_token_file().display().to_string(),
        )
    } else {
        fact(
            "providerToken",
            FactState::Absent,
            format!(
                "no provider token is stored; `{}` stores one",
                statecraft_home::provider_token::SET_COMMAND
            ),
        )
    };
    let boundary = match &probed.self_test {
        Ok(()) => fact(
            "boundarySelfTest",
            FactState::Present,
            format!(
                "the {} boundary's self-test passed for the {adapter} adapter's provider profile",
                std::env::consts::OS
            ),
        ),
        Err(why) => fact("boundarySelfTest", FactState::Refused, why.clone()),
    };
    RunPath {
        facts: vec![
            executable,
            version,
            qualification,
            token,
            product_home(home),
            loopback_bind(),
            boundary,
        ],
    }
}

/// The product home exists and a file can be created and removed in it.
fn product_home(home: &Path) -> RunPathFact {
    const NAME: &str = "productHome";
    if !home.is_dir() {
        return fact(
            NAME,
            FactState::Absent,
            format!("{} is not a directory", home.display()),
        );
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let probe = home.join(format!(".doctor-probe-{}-{nanos}", std::process::id()));
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map(drop);
    match made.and_then(|()| std::fs::remove_file(&probe)) {
        Ok(()) => fact(NAME, FactState::Present, home.display().to_string()),
        Err(e) => {
            let _ = std::fs::remove_file(&probe);
            fact(
                NAME,
                FactState::Refused,
                format!(
                    "{}: a file could not be created and removed: {e}",
                    home.display()
                ),
            )
        }
    }
}

/// A socket binds `127.0.0.1:0` and is closed at once.
fn loopback_bind() -> RunPathFact {
    const NAME: &str = "loopbackBind";
    match std::net::TcpListener::bind(("127.0.0.1", 0)) {
        Ok(listener) => {
            drop(listener);
            fact(NAME, FactState::Present, "127.0.0.1:0 bound and closed")
        }
        Err(e) => fact(NAME, FactState::Refused, format!("127.0.0.1:0: {e}")),
    }
}
