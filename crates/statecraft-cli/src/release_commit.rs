// Spec 211 section 3.2: which builds name a commit. The build script and the
// tests both compile this file, so what is tested is what fixes the commit.

/// The repository whose tag builds are this project's releases.
pub const REPOSITORY: &str = "statecrafting/statecraft-cli";

/// The commit a build fixes, from what GitHub Actions tells a job: what
/// started it, its repository and its commit. `None` for a build that no tag
/// of [`REPOSITORY`] started. An error where one did and named no commit:
/// that program would deny being the release it is.
pub fn release_commit(
    ref_type: Option<&str>,
    repository: Option<&str>,
    sha: Option<&str>,
) -> Result<Option<String>, String> {
    if ref_type != Some("tag") || repository != Some(REPOSITORY) {
        return Ok(None);
    }
    let sha = sha.unwrap_or_default();
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if sha.len() == 40 && sha.bytes().all(hex) {
        Ok(Some(sha.to_string()))
    } else {
        Err(format!(
            "a tag of {REPOSITORY} started this build, and GITHUB_SHA is not a commit: {sha:?}"
        ))
    }
}
