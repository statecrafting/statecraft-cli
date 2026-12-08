//! Revision 37 of the two templates revision 38 changed (spec 133): the
//! registered `ci-gate.sh` and CI workflow with revision 38's additions
//! removed, each checked against the SHA-256 of the template as main held it
//! at 017a5c98b, so what this returns is revision 37's body byte for byte,
//! not an approximation.

use statecraft_environment::digest::digest_bytes;

const GATE: &str = "scripts/statecraft/ci-gate.sh";
const WORKFLOW: &str = ".github/workflows/statecraft-ci.yml";

/// The templates revision 38 changed, with the digest of each one's revision
/// 37 body.
pub const CHANGED: [(&str, &str); 2] = [
    (
        GATE,
        "7b1dc7567da3ea3dfd99f9b044a0906cc195723e6e7e0b1406ec8c776540d3de",
    ),
    (
        WORKFLOW,
        "9294ca6031e99dfd15c7665013c1408b0aa3b706300414d011ab962b6a7bba00",
    ),
];

/// The blocks revision 38 added to `path`: each runs from its first line,
/// found exactly once, up to and not including the next line equal to the
/// second.
fn added(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        GATE => vec![
            (
                "# A move to complete needs the owner exception by the same rule (revision 38,",
                "# The owner exception is the owner's signed act (revision 37, spec 119).",
            ),
            (
                "# Revision 38 (spec 133): the specs this candidate moves to complete, read",
                "# Revision 37 (spec 119): what the owner signs, and how it is found. The",
            ),
            (
                "    # Revision 38 (spec 133): under the completion policy `owner`, a move to",
                "    # Revision 37 (spec 119): every rule above that required the exception",
            ),
            (
                "# Revision 38 (spec 133): a move to complete is named. Under the completion",
                "# Revision 19 (spec 060): a blocked gate names what failed. Best effort and",
            ),
        ],
        WORKFLOW => vec![
            (
                "      completion: ${{ steps.authority.outputs.completion }}",
                "    steps:",
            ),
            (
                "          # Revision 38 (spec 133): under the completion policy `owner`, read",
                "      # Revision 4, rule 6: a cache, never a check. The key is the pin, so a",
            ),
            (
                "          COMPLETION: ${{ needs.governance.outputs.completion }}",
                "        run: echo \"owner exception approved for a pull request whose review was ${RESULT} (authority change ${AUTHORITY_CHANGE}, ratification ${RATIFICATION}, completion ${COMPLETION})\"",
            ),
        ],
        _ => panic!("revision 38 did not change {path}"),
    }
}

/// Revision 38's text and revision 37's in `path`, each found exactly once.
fn reworded(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        GATE => vec![],
        WORKFLOW => vec![
            (
                "    # (spec 068): findings that are all low and answered need none. Revision
    # 38 (spec 133): any pull request that moves a spec to complete under the
    # completion policy `owner`.
",
                "    # (spec 068): findings that are all low and answered need none.
",
            ),
            (
                " || needs.governance.outputs.completion == 'true' || ",
                " || ",
            ),
            (
                ", ratification ${RATIFICATION}, completion ${COMPLETION})\"",
                ", ratification ${RATIFICATION})\"",
            ),
        ],
        _ => panic!("revision 38 did not change {path}"),
    }
}

/// Revision 37's body of `path`, from revision 38's `body`.
pub fn before(path: &str, body: &str) -> String {
    let digest = CHANGED
        .iter()
        .find(|(changed, _)| *changed == path)
        .unwrap_or_else(|| panic!("revision 38 did not change {path}"))
        .1;
    let mut lines: Vec<&str> = body.split_inclusive('\n').collect();
    for (first, stop) in added(path) {
        let at = |l: &&str, want: &str| l.strip_suffix('\n') == Some(want);
        let starts: Vec<usize> = (0..lines.len()).filter(|i| at(&lines[*i], first)).collect();
        assert_eq!(starts.len(), 1, "{path}: {first}");
        let end = (starts[0]..lines.len())
            .find(|i| at(&lines[*i], stop))
            .unwrap_or_else(|| panic!("{path}: no `{stop}` after `{first}`"));
        lines.drain(starts[0]..end);
    }
    let mut text = lines.concat();
    for (new, old) in reworded(path) {
        assert_eq!(text.matches(new).count(), 1, "{path}: {new}");
        text = text.replacen(new, old, 1);
    }
    assert!(!text.contains("spec 133"), "{path}");
    assert_eq!(digest_bytes(text.as_bytes()), digest, "{path}: revision 37");
    text
}
