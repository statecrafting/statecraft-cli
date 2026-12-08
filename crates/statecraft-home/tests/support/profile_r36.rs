//! Revision 36 of the one template revision 37 changed (spec 119): the
//! registered `ci-gate.sh` with revision 37's additions removed, checked
//! against the SHA-256 of the template as main held it at 9bfef8487, so what
//! this returns is revision 36's body byte for byte, not an approximation.

use statecraft_environment::digest::digest_bytes;

/// The template revision 37 changed, with the digest of its revision 36
/// body.
pub const CHANGED: [(&str, &str); 1] = [(
    "scripts/statecraft/ci-gate.sh",
    "cd7f27a1356621a659358a4e6cee99256f37dd2179fae971813b037d60217560",
)];

/// The blocks revision 37 added: each runs from its first line, found
/// exactly once, up to and not including the next line equal to the second.
const ADDED: [(&str, &str); 4] = [
    (
        "# The owner exception is the owner's signed act (revision 37, spec 119).",
        "# Inputs, all from the environment: NEEDS_JSON (toJSON(needs)), EVENT_NAME,",
    ),
    (
        "# Revision 37 (spec 119): what the owner signs, and how it is found. The",
        "blocked=0",
    ),
    (
        "    # Revision 37 (spec 119): every rule above that required the exception",
        "  fi",
    ),
    (
        "# Revision 37 (spec 119): the approved exception is admitted only with the",
        "if [ \"$release_candidate\" = yes ]; then",
    ),
];

/// Revision 37's text and revision 36's, each found exactly once.
const REWORDED: [(&str, &str); 2] = [
    (
        "# which read the recorded review through the API. On pull_request the pull
# request's number is read from GITHUB_REF (refs/pull/<n>/merge), which the
# runner sets.
",
        "# which read the recorded review through the API.
",
    ),
    ("post_merge=no\nexception_required=no\n", "post_merge=no\n"),
];

/// Revision 36's body of `path`, from revision 37's `body`.
pub fn before(path: &str, body: &str) -> String {
    assert_eq!(path, CHANGED[0].0, "revision 37 did not change {path}");
    let mut lines: Vec<&str> = body.split_inclusive('\n').collect();
    for (first, stop) in ADDED {
        let at = |l: &&str, want: &str| l.strip_suffix('\n') == Some(want);
        let starts: Vec<usize> = (0..lines.len()).filter(|i| at(&lines[*i], first)).collect();
        assert_eq!(starts.len(), 1, "{path}: {first}");
        let end = (starts[0]..lines.len())
            .find(|i| at(&lines[*i], stop))
            .unwrap_or_else(|| panic!("{path}: no `{stop}` after `{first}`"));
        lines.drain(starts[0]..end);
    }
    let mut text = lines.concat();
    for (new, old) in REWORDED {
        assert_eq!(text.matches(new).count(), 1, "{path}: {new}");
        text = text.replacen(new, old, 1);
    }
    assert!(!text.contains("spec 119"), "{path}");
    assert_eq!(
        digest_bytes(text.as_bytes()),
        CHANGED[0].1,
        "{path}: revision 36"
    );
    text
}
