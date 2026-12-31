//! Spec 211: the program says which release it is. Section 3.4's table.

#[path = "../src/release_commit.rs"]
mod release_commit;

use release_commit::{REPOSITORY, release_commit};
use statecraft_cli::commands::Verb;
use statecraft_cli::render::Format;
use std::path::Path;
use std::process::{Command, Output};

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const NONE: &str = "commit none: not built by this project's release";

/// The program with an empty environment but for `HOME`, if one is given.
fn run(dir: &Path, home: Option<&Path>, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"));
    command.args(args).current_dir(dir).env_clear();
    if let Some(home) = home {
        command.env("HOME", home);
    }
    command.output().unwrap()
}

fn text(o: &Output) -> String {
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(o.stderr.is_empty(), "{o:?}");
    String::from_utf8(o.stdout.clone()).unwrap()
}

/// The version `Cargo.lock` records for the library, read here on its own.
fn locked_library() -> String {
    let lock = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    let lock = std::fs::read_to_string(lock).unwrap();
    let block = lock
        .split("[[package]]")
        .find(|b| b.contains("name = \"spec-spine-core\""))
        .unwrap();
    let line = block.lines().find(|l| l.starts_with("version = ")).unwrap();
    line.trim_start_matches("version = ")
        .trim_matches('"')
        .into()
}

/// The commit this very build fixed: none, unless the suite itself is built
/// by a tag of the project.
fn this_build() -> Option<&'static str> {
    Some(env!("STATECRAFT_RELEASE_COMMIT")).filter(|c| !c.is_empty())
}

#[test]
fn both_spellings_state_the_three_facts_in_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let said = text(&run(dir.path(), Some(dir.path()), &["version"]));
    let commit = this_build().map_or(NONE.to_string(), |c| format!("commit {c}"));
    assert_eq!(
        said,
        format!(
            "statecraft-cli {}\nspec-spine-core {}\n{commit}\n",
            env!("CARGO_PKG_VERSION"),
            locked_library()
        )
    );
    assert_eq!(
        said,
        text(&run(dir.path(), Some(dir.path()), &["--version"]))
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn json_carries_the_three_members_in_the_envelope() {
    let dir = tempfile::tempdir().unwrap();
    let said = text(&run(dir.path(), None, &["version", "--json"]));
    assert_eq!(said, text(&run(dir.path(), None, &["--version", "--json"])));
    let v: serde_json::Value = serde_json::from_str(&said).unwrap();
    assert_eq!(v["verb"], "version");
    assert_eq!(v["outcome"], "ok");
    assert_eq!(v["exitCode"], 0);
    assert_eq!(
        v["report"],
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "specSpine": locked_library(),
            "commit": this_build(),
        })
    );
}

#[test]
fn it_needs_no_home_and_no_repository() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let expected = text(&run(dir.path(), Some(dir.path()), &["version"]));
    assert_eq!(expected, text(&run(dir.path(), None, &["version"])));

    let closed = dir.path().join("closed");
    std::fs::create_dir(&closed).unwrap();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    let said = run(dir.path(), Some(&closed), &["version"]);
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(expected, text(&said));

    let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(expected, text(&run(repository, None, &["version"])));
}

#[test]
fn an_operand_is_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        &["version", "extra"][..],
        &["--version", "extra"],
        &["version", "--all"],
        &["--version", "--version"],
    ] {
        let o = run(dir.path(), None, args);
        assert_eq!(o.status.code(), Some(3), "{args:?}: {o:?}");
        assert!(o.stdout.is_empty(), "{args:?}: {o:?}");
        let json = run(dir.path(), None, &[args, &["--json"]].concat());
        assert_eq!(json.status.code(), Some(3), "{args:?}: {json:?}");
        let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
        assert_eq!(v["verb"], "version", "{args:?}");
        assert_eq!(v["error"]["kind"], "usage", "{args:?}");
    }
}

#[test]
fn the_option_after_another_verb_stays_that_verbs() {
    let args = ["doctor", "--version"].map(String::from);
    let parsed = statecraft_cli::commands::parse(&args).unwrap();
    assert_eq!(parsed.verb, Verb::Doctor);
    assert_eq!(parsed.rest, ["--version"]);
}

#[test]
fn only_a_tag_of_this_repository_names_a_commit() {
    let tag = |repository, sha| release_commit(Some("tag"), Some(repository), sha);
    assert_eq!(tag(REPOSITORY, Some(SHA)), Ok(Some(SHA.to_string())));
    assert_eq!(REPOSITORY, "statecrafting/statecraft-cli");

    for other in [
        "someone/statecraft-cli",
        "statecrafting/statecraft-cli-fork",
        "Statecrafting/statecraft-cli",
        "",
    ] {
        assert_eq!(tag(other, Some(SHA)), Ok(None), "{other:?}");
    }
    for ref_type in [None, Some("branch"), Some("")] {
        let said = release_commit(ref_type, Some(REPOSITORY), Some(SHA));
        assert_eq!(said, Ok(None), "{ref_type:?}");
    }
    assert_eq!(release_commit(Some("tag"), None, Some(SHA)), Ok(None));
    assert_eq!(release_commit(None, None, None), Ok(None));
}

#[test]
fn a_release_build_with_no_commit_does_not_build() {
    let short = &SHA[..39];
    let upper = SHA.to_uppercase();
    for sha in [None, Some(""), Some(short), Some(upper.as_str())] {
        let said = release_commit(Some("tag"), Some(REPOSITORY), sha);
        assert!(said.is_err(), "{sha:?}: {said:?}");
    }
}

#[test]
fn the_answer_shows_the_commit_or_why_there_is_none() {
    use statecraft_cli::version::answer;
    let released = answer(Some(SHA));
    assert!(
        released
            .render(Format::Human)
            .ends_with(&format!("\ncommit {SHA}\n"))
    );
    assert_eq!(released.value.commit.as_deref(), Some(SHA));
    let other = answer(None);
    assert!(
        other
            .render(Format::Human)
            .ends_with(&format!("\n{NONE}\n"))
    );
    let json = other.render(Format::Json(Verb::Version));
    assert!(json.contains("\"commit\": null"), "{json}");
}
