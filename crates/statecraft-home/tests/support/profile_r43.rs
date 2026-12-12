//! Revision 43 of the one template revision 44 changed (spec 145): the
//! registered `ai-review.sh` with revision 44's derived prefixes taken out
//! and the lines it moved or rewrote put back, checked against the SHA-256 of
//! the template as revision 43 held it, so what this returns is revision
//! 43's body byte for byte, not an approximation.

use statecraft_environment::digest::digest_bytes;

const SCRIPT: &str = "scripts/statecraft/ai-review.sh";

/// The template revision 44 changed, with the digest of its revision 43
/// body.
pub const CHANGED: [(&str, &str); 1] = [(
    SCRIPT,
    "dd46b9e3d02f0906e21d0378126a0e794f0550523bdb3536967c94ef5f531ae3",
)];

const FIRST: &str = "# Revision 44 (spec 145): the derived prefixes. Two trees another required\n";
const STOP: &str = "range=(--no-renames \"${BASE_SHA}...${HEAD_SHA}\")\n";

/// Replace `new` with `old`, once.
fn swap(body: &mut String, new: &str, old: &str) {
    assert_eq!(body.matches(new).count(), 1, "{new}");
    *body = body.replacen(new, old, 1);
}

/// Revision 43's body of `path`, from revision 44's `body`.
pub fn before(path: &str, body: &str) -> String {
    assert_eq!(path, SCRIPT, "revision 44 did not change {path}");
    let mut text = body.to_string();
    let start = text.find(FIRST).expect("the revision 44 block");
    let stop = text[start..].find(STOP).expect("the end of the block") + start;
    text.drain(start..stop);
    swap(
        &mut text,
        "# An unreadable base refuses before anything is read",
        "pathspec=(-- .)\nset -f\nfor prefix in $EXCLUDE; do\n  pathspec+=(\":(exclude)${prefix}\")\ndone\nset +f\n# An unreadable base refuses before anything is read",
    );
    swap(
        &mut text,
        "# digest the head's policy records for it (3.1): never by its path alone.\n",
        "# digest the head's policy records for it (3.1): never by its path alone.\nPOLICY=.statecraft/setup/github-actions-rust.json\n",
    );
    swap(
        &mut text,
        "# nothing here substitutes a candidate document for a missing base one.\n",
        "# nothing here substitutes a candidate document for a missing base one.\nDEFAULT_CONTEXT_PATHS='{{sc:review.default_context_paths}}'\n",
    );
    swap(
        &mut text,
        "while IFS=$'\\t' read -r prefix source kind; do\n",
        "for prefix in $EXCLUDE; do\n",
    );
    swap(
        &mut text,
        "  # Revision 44 (spec 145 section 3.3): a derived prefix is shown with a\n  # trailing `/` and its source, review.exclude when that already names it;\n  # every other prefix review.exclude names is listed as in revision 43.\n  if [ \"$kind\" = derived ]; then\n    echo \"  ${prefix%/}/ (${source}): ${n} changed path(s)\" >> \"$TMPD/excluded-section\"\n  else\n    echo \"  ${prefix}: ${n} changed path(s)\" >> \"$TMPD/excluded-section\"\n  fi\n",
        "  echo \"  ${prefix}: ${n} changed path(s)\" >> \"$TMPD/excluded-section\"\n",
    );
    swap(
        &mut text,
        "done < \"$TMPD/exclude-prefixes\"\nset +f\nif [ \"$excluded_unlisted\"",
        "done\nset +f\nif [ \"$excluded_unlisted\"",
    );
    swap(
        &mut text,
        "  if [ -s \"$TMPD/derived-notes\" ]; then\n    echo \"derived exclusions not applied (revision 44, spec 145):\"\n    cat \"$TMPD/derived-notes\"\n  fi\n",
        "",
    );
    assert!(!text.contains("spec 145"), "{path}");
    assert_eq!(
        digest_bytes(text.as_bytes()),
        CHANGED[0].1,
        "{path}: revision 43"
    );
    text
}
