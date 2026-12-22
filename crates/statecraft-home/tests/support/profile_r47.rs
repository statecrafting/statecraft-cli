//! Revision 47 of the template revision 48 changed (spec 173): exact
//! string swaps undo revision 48, checked against revision 47's SHA-256.

use statecraft_environment::digest::digest_bytes;

const GATE: &str = "scripts/statecraft/ci-gate.sh";

/// The only changed template and the digest of its revision 47 body.
pub const CHANGED: [(&str, &str); 1] = [(
    GATE,
    "913c016969c0eec97a802057bf4e79b1e8a8aaf3e882d6b4e530b524541e3eaf",
)];

/// Revision 48's text and revision 47's, each found exactly once.
fn swaps(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        GATE => vec![
            (
                r###"#                     returned findings, and for a release candidate whose
#                     review was skipped; otherwise inapplicable (revision 2).
#                     Revision 48 (spec 173): also for every pull request
#                     whose review was skipped:oversized or skipped:transient,
#                     a change the review never read
"###,
                r###"#                     returned findings, and for a release candidate whose
#                     review was skipped; otherwise inapplicable (revision 2)
"###,
            ),
            (
                r###"    case "$review_result" in
      # Revision 48 (spec 173): an unread review needs the owner exception.
      skipped:oversized | skipped:transient)
        if [ "$exception_rule" = owner-exception ] || [ "$release_candidate" = yes ]; then rule=required; else rule=inapplicable; fi ;;
      skipped:*)"###,
                r###"    case "$review_result" in
      skipped:*)"###,
            ),
            (
                r###"    # Revision 48 (spec 173): name the unread class and the transient remedy.
    # The findings block above reads only the result `findings`, so an
    # unread review that the exception does not admit is blocked here.
    if [ "$exception_rule" = owner-exception ] && [ "$result" != success ]; then
      case "$review_result" in
        skipped:oversized | skipped:transient)
          remedy=""
          if [ "$review_result" = skipped:transient ]; then
            remedy="; re-running the review job is the first remedy: a re-run that reviews the head supersedes the skip; the exception is for a review that keeps failing"
          fi
          block "the AI review was ${review_result} (it never read this change) and the owner exception '${job}' was not approved for this run (it ended '${result}')${remedy}"
          continue ;;
      esac
    fi
    # Revision 5, rule 2: a change to the gate is the owner's, so the
"###,
                r###"    # Revision 5, rule 2: a change to the gate is the owner's, so the
"###,
            ),
            (
                r###"        # Revision 48 (spec 173): every unread entry needs its recorded exception.
        skipped:oversized | skipped:transient)
          if [ "$recorded_exception" != success ]; then
            block "the review recorded for #${pr} was ${recorded_result} (it never read this change) and its owner exception was not approved (it ended '${recorded_exception}')"
            continue
          fi ;;
        skipped:draft | skipped:fork | skipped:dependabot)
          if [ "$entry_rc" = yes ]"###,
                r###"        skipped:draft | skipped:fork | skipped:dependabot | skipped:oversized | skipped:transient)
          if [ "$entry_rc" = yes ]"###,
            ),
        ],
        _ => panic!("revision 48 did not change {path}"),
    }
}

/// Revision 47's body of `path`, from revision 48's `body`.
pub fn before(path: &str, body: &str) -> String {
    let digest = CHANGED
        .iter()
        .find(|(changed, _)| *changed == path)
        .unwrap_or_else(|| panic!("revision 48 did not change {path}"))
        .1;
    let mut text = body.to_string();
    for (new, old) in swaps(path) {
        assert_eq!(text.matches(new).count(), 1, "{path}: {new}");
        text = text.replacen(new, old, 1);
    }
    assert!(!text.contains("spec 173"), "{path}");
    assert_eq!(digest_bytes(text.as_bytes()), digest, "{path}: revision 47");
    text
}
