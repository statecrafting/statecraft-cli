//! Revision 40 of the one template revision 41 changed (spec 141): the
//! registered `ci-gate.sh` with revision 41's additions removed, checked
//! against the SHA-256 of the template as revision 40 held it, so what this
//! returns is revision 40's body byte for byte, not an approximation.
//! Revision 41 only adds lines to it: the flag check stands beside spec 119's
//! verification, which is unchanged.

use statecraft_environment::digest::digest_bytes;

const GATE: &str = "scripts/statecraft/ci-gate.sh";

/// The template revision 41 changed, with the digest of its revision 40 body.
pub const CHANGED: [(&str, &str); 1] = [(
    GATE,
    "6901ecea440a20d937ec8156d7f57af9b31107a4b9e088c5b87d1ef2c9c1f900",
)];

/// The blocks revision 41 added to `path`: each runs from its first line,
/// found exactly once, up to and not including the next line equal to the
/// second.
fn added(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        GATE => vec![
            (
                r###"# A security key's signature carries a flags byte that OpenSSH does not judge"###,
                r###"# Inputs, all from the environment: NEEDS_JSON (toJSON(needs)), EVENT_NAME,"###,
            ),
            (
                r###"# Revision 41 (spec 141 section 3.3): the one option an entry may carry, the"###,
                r###"# owner_signed <pull request> <head>: 0 when a comment of the pull request"###,
            ),
            (r###"  local marked refused="""###, r###"  signed_by="""###),
            (
                r###"  : > "$work/signer-keys""###,
                r###"  while IFS= read -r signer; do"###,
            ),
            (
                r###"    # Revision 41: the mark is taken off, and admitted only before a"###,
                r###"    if [[ ! "$signer" =~ $SIGNER_RE ]]; then"###,
            ),
            (
                r###"    printf '%s %s\n' "$marked" "$signer" >> "$work/signer-keys""###,
                r###"    printf 'owner namespaces="%s" %s\n' "$SIGN_NAMESPACE" "$signer" >> "$work/allowed-signers""###,
            ),
            (
                r###"      # Revision 41: ssh-keygen has said whose signature it is, and says"###,
                r###"      return 0"###,
            ),
            (
                r###"  if [ -n "$refused" ]; then"###,
                r###"  signature_why="its comments carry ${count} SSH signature(s) and none verifies against a pinned owner key for this head""###,
            ),
        ],
        _ => panic!("revision 41 did not change {path}"),
    }
}

/// Revision 40's body of `path`, from revision 41's `body`.
pub fn before(path: &str, body: &str) -> String {
    let digest = CHANGED
        .iter()
        .find(|(changed, _)| *changed == path)
        .unwrap_or_else(|| panic!("revision 41 did not change {path}"))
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
    let text = lines.concat();
    assert!(!text.contains("spec 141"), "{path}");
    assert_eq!(digest_bytes(text.as_bytes()), digest, "{path}: revision 40");
    text
}
