//! Revision 54 of the three templates revision 55 changed (spec 215): what
//! revision 55 wrote is taken out and each result is checked against its
//! revision 54 SHA-256, so the fixture returns the original bytes.

use statecraft_environment::digest::digest_bytes;

pub const GUIDE: &str = ".statecraft/REVIEW.md";
pub const REVIEW: &str = "scripts/statecraft/ai-review.sh";
pub const GATE: &str = "scripts/statecraft/ci-gate.sh";

/// The templates revision 55 changed and the digests of their revision 54 bodies.
pub const CHANGED: [(&str, &str); 3] = [
    (
        GUIDE,
        "79f32c144e7ab509397169c3582bbb59110c7086984878efe1a14289c6c1dcf1",
    ),
    (
        REVIEW,
        "091fc27a41d0b3af19e969d0f4322941eedfe2db7f2c1e3f75a8666305ec0cda",
    ),
    (
        GATE,
        "0bbc0cf855fbecda2b5376daf10b3c1fe5ac19d6f230be9b0ffb102ae7bb0efe",
    ),
];

/// Each text revision 55 wrote: where it begins, and the text after it, which
/// stays.
const GUIDE_WROTE: [(&str, &str); 1] = [("8. **An owner act the gate", "\n## What a finding is")];
const REVIEW_WROTE: [(&str, &str); 7] = [
    (
        "# The owner acts the gate requires (revision 55)",
        "\nout()",
    ),
    ("    --argjson acts \"$owner_acts_json\"", "    '{profile:"),
    (
        "\n      + (if $acts == null then",
        "' \\\n    > \"$EVIDENCE_DIR/ai-review-evidence.json\"",
    ),
    (
        "# Revision 55 (spec 215): what the list",
        "# Revision 52 (spec 205): the line on",
    ),
    ("  owner_acts_said\n", "  bump_said\n  echo \"---\""),
    (
        "# Revision 55 (spec 215): the changes for which",
        "# The input of one call:",
    ),
    (
        "  if [ -s \"$TMPD/owner-acts\" ]; then\n    echo\n",
        "  if [ -s \"$TMPD/bump-text\" ]; then\n    echo\n",
    ),
];
const GATE_WROTE: [(&str, &str); 13] = [
    ("  : > \"$work/approved-text-paths\"\n", "  while IFS="),
    (
        "      printf '%s\\n' \"$shown\" >> \"$work/approved-text-paths\"\n      continue\n    fi\n    if ! plain_spec",
        "      continue\n    fi\n    if ! plain_spec",
    ),
    (
        "      printf '%s\\n' \"$shown\" >> \"$work/approved-text-paths\"\n      continue\n    fi\n    for side",
        "      continue\n    fi\n    for side",
    ),
    (
        "      printf '%s\\n' \"$shown\" >> \"$work/approved-text-paths\"\n      continue\n    fi\n    text_changes",
        "      continue\n    fi\n    text_changes",
    ),
    ("    if [ -s \"$work/text-parts\" ]; then", "    while IFS="),
    (
        "# Revision 55 (spec 215): `ci-gate.sh owner-acts",
        "for input in NEEDS_JSON",
    ),
    ("[ \"$owner_acts\" = no ] && ", "! jq -e --arg e"),
    (": > \"$work/touched\"\n", "if [ \"$trusted\""),
    (": > \"$work/ratified-paths\"\n", "case "),
    (
        "        printf '%s\\n' \"$path\" >> \"$work/ratified-paths\"\n      elif",
        "      elif",
    ),
    (
        "        printf '%s\\n' \"$path\" >> \"$work/ratified-paths\"\n      fi",
        "      fi",
    ),
    (": > \"$work/completed-paths\"\ncase", "case "),
    (
        "        printf '%s\\n' \"$path\" >> \"$work/completed-paths\"\n",
        "      fi",
    ),
];
/// The last block of the gate, apart: it repeats words of the ones before it.
const GATE_LIST: (&str, &str) = (
    "# Revision 55 (spec 215): the list ends here.",
    "delivered=no\n",
);

/// `now`, the template or a rendering of it, with revision 54's text put back.
pub fn undone(path: &str, now: &str) -> String {
    let mut body = now.to_string();
    let wrote: Vec<(&str, &str)> = match path {
        GUIDE => GUIDE_WROTE.to_vec(),
        REVIEW => REVIEW_WROTE.to_vec(),
        GATE => [&[GATE_LIST], &GATE_WROTE[..]].concat(),
        other => panic!("revision 55 changed no {other}"),
    };
    if path == REVIEW {
        // A path with a line break is no value for `awk -v` everywhere, and
        // no line of a list.
        for (new, old) in [
            (
                r#"p="$path" awk -F '\t' '$1 == ENVIRON["p"]"#,
                r#"awk -F '\t' -v p="$path" '$1 == p"#,
            ),
            (
                r#""${path//$'\n'/?}" >> "$TMPD/reviewed""#,
                r#""$path" >> "$TMPD/reviewed""#,
            ),
        ] {
            assert_eq!(body.matches(new).count(), 1, "{new}");
            body = body.replace(new, old);
        }
    }
    for (from, to) in wrote {
        assert_eq!(body.matches(from).count(), 1, "{from}");
        let start = body.find(from).unwrap();
        // `to` may be the end of `from` itself.
        let end = (start + 1..body.len())
            .find(|&at| body.is_char_boundary(at) && body[at..].starts_with(to))
            .unwrap_or_else(|| panic!("{to}"));
        body.replace_range(start..end, "");
    }
    body
}

/// The registered body of `path` as revision 54 held it, byte for byte.
pub fn before(path: &str, now: &str) -> String {
    let want = CHANGED.iter().find(|(p, _)| *p == path).unwrap().1;
    let body = undone(path, now);
    assert_eq!(digest_bytes(body.as_bytes()), want, "{path}");
    body
}
