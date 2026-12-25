//! Revision 50 of the three templates revision 51 changed (spec 196): what
//! revision 51 added is cut out, and each result is checked against its
//! revision 50 SHA-256, so the fixture returns the original bytes.

use statecraft_environment::digest::digest_bytes;

const REVIEW: &str = "scripts/statecraft/ai-review.sh";
const GATE: &str = "scripts/statecraft/ci-gate.sh";
const REVIEW_WORKFLOW: &str = ".github/workflows/statecraft-ai-review.yml";

/// The templates revision 51 changed and the digests of their revision 50 bodies.
pub const CHANGED: [(&str, &str); 3] = [
    (
        REVIEW,
        "81fcaf5ba707af5a58c9d049ae627bcc07cfe14a427de37608d3d7b305e99d05",
    ),
    (
        GATE,
        "c7a9aa635dff8364654199c1522139c942dd38562268000945f2083bb877b229",
    ),
    (
        REVIEW_WORKFLOW,
        "00e6f67c9a9defd18b5c03b637ee6984d55f2274b7eb0aed3fc3ce8e3918aaef",
    ),
];

/// What revision 51 added, from the first text up to the second, which stays.
fn added(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        REVIEW => vec![
            (
                "# Revision 51 (spec 196): what the comparison tool the base's",
                "for input in BASE_SHA HEAD_SHA PR_NUMBER REPO DIFF_CAP",
            ),
            (
                "# The version bump comparison (revision 51), where",
                "\nout() { printf",
            ),
            ("    --argjson bump \"$bump_json\"", "    '{profile: {id:"),
            (
                "\n      + (if $bump == null then {}",
                "' \\\n    > \"$EVIDENCE_DIR/ai-review-evidence.json\"",
            ),
            (
                "# Revision 51 (spec 196): on a version bump, the files",
                "git diff \"${range[@]}\" \"${pathspec[@]}\" > \"$TMPD/pr-diff.txt\"",
            ),
            (
                "# Revision 51 (spec 196 section 3.4): the files",
                "diff_digest=\"$(sha256sum < \"$TMPD/pr-diff.txt\"",
            ),
            (
                "# Revision 51 (spec 196 section 3.4): said only",
                "# The input of one call: the governance context",
            ),
            (
                "  if [ -s \"$TMPD/bump-text\" ]; then\n    echo\n",
                "  if [ -s \"$TMPD/managed\" ]; then\n    echo\n",
            ),
        ],
        GATE => vec![(
            ", (.parameters.bumpLabels // empty)",
            "' \"$work/policy.json\"\n    echo \"$POLICY\"",
        )],
        REVIEW_WORKFLOW => vec![
            (
                "{{sc:review.bump_step}}",
                "      # Every value that carries contributor text",
            ),
            (
                "{{sc:review.bump_env}}",
                "        run: |\n          script=",
            ),
        ],
        other => panic!("{other} did not change at revision 51"),
    }
}

/// The registered body of `path` as revision 50 held it, byte for byte.
pub fn before(path: &str, now: &str) -> String {
    let mut body = now.to_string();
    for (from, to) in added(path) {
        assert_eq!(body.matches(from).count(), 1, "{path}: {from}");
        let start = body.find(from).unwrap();
        let end = start + body[start..].find(to).unwrap();
        body.replace_range(start..end, "");
    }
    let want = CHANGED.iter().find(|(p, _)| *p == path).unwrap().1;
    assert_eq!(digest_bytes(body.as_bytes()), want, "{path}");
    body
}
