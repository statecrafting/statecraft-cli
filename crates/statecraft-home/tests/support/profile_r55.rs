//! Revision 55 of the one template revision 56 changed (spec 220): the time
//! limits are taken out and the result is checked against its revision 55
//! SHA-256, so the fixture returns the original bytes.

use statecraft_environment::digest::digest_bytes;

pub const WORKFLOW: &str = ".github/workflows/statecraft-ci.yml";
const DIGEST: &str = "3ad40ad216bf81c20ee81741f207469be23d99eb1df943035fe46cb9525c2bca";
const RUNS_ON: &str = "    runs-on: {{sc:ci.runner}}\n";
const CODE: &str = "    timeout-minutes: {{sc:ci.code.timeout_minutes}}\n";
const OTHER: &str = "    timeout-minutes: 20\n";

/// The template as revision 55 held it.
pub fn before(now: &str) -> String {
    assert_eq!(now.matches(CODE).count(), 1);
    assert_eq!(now.matches(OTHER).count(), 8);
    let was = now
        .replace(&format!("{RUNS_ON}{CODE}"), RUNS_ON)
        .replace(&format!("{RUNS_ON}{OTHER}"), RUNS_ON);
    assert_eq!(digest_bytes(was.as_bytes()), DIGEST, "{WORKFLOW}");
    was
}
