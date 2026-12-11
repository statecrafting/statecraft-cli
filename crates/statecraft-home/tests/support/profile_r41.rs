//! Revision 41 of the one template revision 42 changed (spec 142): the
//! registered review guide with revision 42's two rules removed, checked
//! against the SHA-256 of the template as revision 41 held it, so what this
//! returns is revision 41's body byte for byte, not an approximation.

use statecraft_environment::digest::digest_bytes;

const GUIDE: &str = ".statecraft/REVIEW.md";

/// The template revision 42 changed, with the digest of its revision 41 body.
pub const CHANGED: [(&str, &str); 1] = [(
    GUIDE,
    "e816749df90e9f83368e590bb64e8d4bb7e271b8940c61daca873dc7691b56df",
)];

/// The first line revision 42 added, and the line after the last.
const FIRST: &str = "6. **The base text of a changed file is what the change replaces.** When a";
const STOP: &str = "";

/// Revision 41's body of `path`, from revision 42's `body`.
pub fn before(path: &str, body: &str) -> String {
    let digest = CHANGED
        .iter()
        .find(|(changed, _)| *changed == path)
        .unwrap_or_else(|| panic!("revision 42 did not change {path}"))
        .1;
    let mut lines: Vec<&str> = body.split_inclusive('\n').collect();
    let at = |l: &&str, want: &str| l.strip_suffix('\n') == Some(want);
    let starts: Vec<usize> = (0..lines.len()).filter(|i| at(&lines[*i], FIRST)).collect();
    assert_eq!(starts.len(), 1, "{path}: {FIRST}");
    let end = (starts[0]..lines.len())
        .find(|i| at(&lines[*i], STOP))
        .unwrap_or_else(|| panic!("{path}: no blank line after `{FIRST}`"));
    lines.drain(starts[0]..end);
    let text = lines.concat();
    assert!(!text.contains("The base text of a changed file"), "{path}");
    assert_eq!(digest_bytes(text.as_bytes()), digest, "{path}: revision 41");
    text
}
