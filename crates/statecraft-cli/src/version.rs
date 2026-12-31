//! `version`, also spelled `--version` (spec 211): which release this program
//! is. Everything it answers was fixed when the program was built, so it opens
//! no file, starts no process and uses no network.

use crate::exit::Exit;
use crate::render::{Answer, TOOL};
use serde::Serialize;
use statecraft_home::producer::{PRODUCER_NAME, PRODUCER_VERSION};

/// The report (spec 211 section 3.1). A member may be added; none is removed
/// or retyped without a change to that spec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// The package's version.
    pub version: String,
    /// The version of the spec-spine library this build links.
    pub spec_spine: String,
    /// The commit a release was built from.
    pub commit: Option<String>,
}

/// The commit the build script fixed, if this is a release's build.
pub fn built_from() -> Option<&'static str> {
    Some(env!("STATECRAFT_RELEASE_COMMIT")).filter(|c| !c.is_empty())
}

/// The answer of a program built from `commit`.
pub fn answer(commit: Option<&str>) -> Answer<Version> {
    let value = Version {
        version: env!("CARGO_PKG_VERSION").to_string(),
        spec_spine: PRODUCER_VERSION.to_string(),
        commit: commit.map(str::to_string),
    };
    let text = format!(
        "{TOOL} {}\n{PRODUCER_NAME} {}\ncommit {}\n",
        value.version,
        value.spec_spine,
        commit.unwrap_or("none: not built by this project's release"),
    );
    Answer::new(value, Exit::Ok, text)
}
