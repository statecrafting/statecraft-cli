//! Revision 45 of the one template revision 46 changed (spec 159): the
//! registered `statecraft-ci.yml` with revision 46's two environment markers
//! taken out, by exact string swaps, checked against the SHA-256 of the
//! template as revision 45 held it, so what this returns is revision 45's
//! body byte for byte, not an approximation.

use statecraft_environment::digest::digest_bytes;

const CI: &str = ".github/workflows/statecraft-ci.yml";

/// The template revision 46 changed, with the digest of its revision 45
/// body.
pub const CHANGED: [(&str, &str); 1] = [(
    CI,
    "2b14a1f5f902aee553ee6064519abe71ffbe0bdc433089e2da7b758c22747c05",
)];

/// Replace `new` with `old`, once.
fn swap(body: &mut String, new: &str, old: &str) {
    assert_eq!(body.matches(new).count(), 1, "{new}");
    *body = body.replacen(new, old, 1);
}

/// Revision 45's body of `path`, from revision 46's `body`.
pub fn before(path: &str, body: &str) -> String {
    assert_eq!(path, CI, "revision 46 did not change {path}");
    let mut text = body.to_string();
    swap(&mut text, "{{sc:ci.code.environment}}", "");
    swap(&mut text, "{{sc:ci.code.environment_after}}", "");
    assert!(!text.contains("ci.code.environment"), "{path}");
    assert_eq!(
        digest_bytes(text.as_bytes()),
        CHANGED[0].1,
        "{path}: revision 45"
    );
    text
}
