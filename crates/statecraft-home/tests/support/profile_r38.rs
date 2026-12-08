//! Revision 38 of the two templates revision 39 changed (spec 134): the
//! registered `ci-gate.sh` and CI workflow with revision 39's additions
//! removed and its rewordings undone, each checked against the SHA-256 of the
//! template as main held it at a3ef57c75, so what this returns is revision
//! 38's body byte for byte, not an approximation.

use statecraft_environment::digest::digest_bytes;

const GATE: &str = "scripts/statecraft/ci-gate.sh";
const WORKFLOW: &str = ".github/workflows/statecraft-ci.yml";

/// The templates revision 39 changed, with the digest of each one's revision
/// 38 body.
pub const CHANGED: [(&str, &str); 2] = [
    (
        GATE,
        "b255489d897a17292f7f347efb109e3080696edf202416b2d1154bab333d96eb",
    ),
    (
        WORKFLOW,
        "f4f8a6c2caaead96b51a9fc5569b9b8744de5c8d293bb78462e76716ee1a937b",
    ),
];

/// The blocks revision 39 added to `path`: each runs from its first line,
/// found exactly once, up to and not including the next line equal to the
/// second.
fn added(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        GATE => vec![
            (
                r###"# Revision 39 (spec 134): under the completion policy `delivery`, the one move"###,
                r###"# Revision 37 (spec 119): what the owner signs, and how it is found. The"###,
            ),
            (
                r###"# Revision 39 (spec 134): a queue entry is one squashed commit, so the commits"###,
                r###"# Revision 38 (spec 133): a move to complete is named. Under the completion"###,
            ),
        ],
        WORKFLOW => vec![(
            r###"          # Revision 39 (spec 134): under `delivery`, a move to complete needs"###,
            r###"          completion=false"###,
        )],
        _ => panic!("revision 39 did not change {path}"),
    }
}

/// Revision 39's text and revision 38's in `path`, each found exactly once
/// when it is undone, in this order.
fn reworded(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        GATE => vec![
            (
                r###"# to `delivery` needs the exception too. Where the base says `delivery`
# (revision 39, spec 134), a move to complete needs the exception too unless
# the candidate has the shape of the completion commit `land open` makes
# (spec 085 section 3.4). The gate proves the shape and not who made it: a
# hand-made commit of the same shape passes.
"###,
                r###"# to `delivery` needs the exception too. Where the base says `delivery`, a
# move to complete is reported and the gate asks nothing for it.
"###,
            ),
            (
                r###"# covers a candidate that is both. Under `delivery` (revision 39, spec 134)
# it needs the same unless it is land open's completion commit.
"###,
                r###"# covers a candidate that is both. Under `delivery` it is reported.
"###,
            ),
            (
                r###"  say "completion: the completion policy at the base is ${completion_policy}, and this candidate moves a spec to complete, or sets the policy to delivery:"
"###,
                r###"  say "completion: the completion policy at the base is owner, and this candidate moves a spec to complete, or sets the policy to delivery:"
"###,
            ),
            (
                r###"elif [ "$delivered" = yes ]; then
  say "completion: this candidate moves a spec to complete in the shape of land open's completion commit, and the completion policy at the base is delivery (spec 085), so the gate asks no owner exception for it:"
  say "$(cat "$work/completed")"
"###,
                r###""###,
            ),
            (
                r###"  say "completion: this candidate moves a spec to complete under the completion policy delivery; reported on ${EVENT_NAME}, it was judged on its pull request:"
"###,
                r###"  say "completion: this candidate moves a spec to complete, and the completion policy at the base is delivery (spec 085), so the gate asks no owner exception for it:"
"###,
            ),
        ],
        WORKFLOW => vec![
            (
                r###"            moved=false
            while IFS= read -r path; do
              case "$path" in spec.md | */spec.md) ;; *) continue ;; esac
              if [ "$(implementation_at "$HEAD_SHA" "$path")" = complete ] && [ "$(implementation_at "$BASE_SHA" "$path")" != complete ]; then
                moved=true
              fi
            done < "${work}/changed-all"
            if [ "$moved" = false ]; then
              echo "completion: the policy at the base is delivery (spec 085), and no spec moves to complete"
            elif completion_commit "$(git merge-base "$BASE_SHA" "$HEAD_SHA")" "$HEAD_SHA" && completion_line "$HEAD_SHA"; then
              echo "completion: the policy at the base is delivery (spec 085) and the candidate has the shape of land open's completion commit; the gate asks no owner exception for it"
            else
              completion=true
              echo "completion: the policy at the base is delivery and the candidate is not land open's completion commit (${shape_why}); the owner exception is required for this run"
            fi
"###,
                r###"            echo "completion: the policy at the base is delivery (spec 085); the gate asks no owner exception for a move to complete"
"###,
            ),
            (
                r###"    # completion policy `owner`. Revision 39 (spec 134): and under `delivery`,
    # unless it has the shape of land open's completion commit.
"###,
                r###"    # completion policy `owner`.
"###,
            ),
        ],
        _ => panic!("revision 39 did not change {path}"),
    }
}

/// Revision 38's body of `path`, from revision 39's `body`.
pub fn before(path: &str, body: &str) -> String {
    let digest = CHANGED
        .iter()
        .find(|(changed, _)| *changed == path)
        .unwrap_or_else(|| panic!("revision 39 did not change {path}"))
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
    let mut text = lines.concat();
    for (new, old) in reworded(path) {
        assert_eq!(text.matches(new).count(), 1, "{path}: {new}");
        text = text.replacen(new, old, 1);
    }
    assert!(!text.contains("spec 134"), "{path}");
    assert_eq!(digest_bytes(text.as_bytes()), digest, "{path}: revision 38");
    text
}
