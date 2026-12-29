//! Revision 51 of the one template revision 52 changed (spec 205): what
//! revision 52 wrote is put back, and the result is checked against its
//! revision 51 SHA-256, so the fixture returns the original bytes.

use statecraft_environment::digest::digest_bytes;

/// The template revision 52 changed and the digest of its revision 51 body.
pub const CHANGED: [(&str, &str); 1] = [(
    "scripts/statecraft/ai-review.sh",
    "d489b374a44c62f7469041735628c273c7c993a19eacb668955baf3f26d7695a",
)];

/// What revision 52 wrote: from the first text up to the second, which stays,
/// and what revision 51 held in its place.
const WROTE: [(&str, &str, &str); 12] = [
    (
        "# Revision 52 (spec 205): the one line that says",
        "# Publication is a separate step, after",
        "",
    ),
    (
        " \"$BUMP_LINE\"'\n    ($record | fromjson)",
        "\n    ($record | fromjson)",
        " '",
    ),
    (
        ").\"\n           + ($r.bumpLabels | bump_line",
        ",\n         text: $text}}",
        r#").")"#,
    ),
    (
        "  # Revision 52 (spec 205): `bump` says whether",
        "  none() {\n",
        "",
    ),
    (
        "    printf '%s\\n' \"${2:-true}\" > \"$at/bump\"\n",
        r#"    echo "bump labels: no file is left out"#,
        "",
    ),
    (
        " false; fi\n  # The tool sees the two commits",
        "; fi\n  # The tool sees the two commits",
        "",
    ),
    (
        "# Revision 52 (spec 205): the line on the version bump",
        "# A visible skip: recorded, summarized",
        "",
    ),
    (
        "    bump_said\n    echo \"This pull",
        r#"    echo "This pull request was **not**"#,
        "",
    ),
    (
        r#" --argjson bump "${2:-true}" '{bump: $bump, why"#,
        r#"why: $why}')""#,
        " '{",
    ),
    (
        "    local bump=true\n",
        "    return\n",
        "    bump_none \"$(head -n 1 \"$at/why\")\"\n",
    ),
    (
        "  # Revision 52 (spec 205): the record keeps the notes",
        "  jq -j '.files[] | .,",
        "  bump_json=\"$(jq -c .record \"$TMPD/bump.json\")\"\n",
    ),
    ("  bump_said\n  echo \"---\"", r#"  echo "---""#, ""),
];

/// `now`, the template or a rendering of it, with revision 51's text put back.
pub fn undone(now: &str) -> String {
    let mut body = now.to_string();
    for (from, to, was) in WROTE {
        assert_eq!(body.matches(from).count(), 1, "{from}");
        let start = body.find(from).unwrap();
        let end = start + body[start..].find(to).unwrap();
        body.replace_range(start..end, was);
    }
    body
}

/// The registered body of `path` as revision 51 held it, byte for byte.
pub fn before(path: &str, now: &str) -> String {
    let want = CHANGED.iter().find(|(p, _)| *p == path).unwrap().1;
    let body = undone(now);
    assert_eq!(digest_bytes(body.as_bytes()), want, "{path}");
    body
}
