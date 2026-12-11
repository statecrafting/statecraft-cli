//! Revision 39 of the one template revision 40 changed (spec 140): the
//! registered `ci-gate.sh` with revision 40's additions removed, checked
//! against the SHA-256 of the template as main held it at 11d4faf07, so what
//! this returns is revision 39's body byte for byte, not an approximation.
//! Revision 40 changes no other template: the CI workflow's `external` and
//! `none` supply-chain jobs are rendered by the planner in place of the cargo
//! job, which the template still carries as revision 39 did.

use statecraft_environment::digest::digest_bytes;

const GATE: &str = "scripts/statecraft/ci-gate.sh";

/// The template revision 40 changed, with the digest of its revision 39 body.
pub const CHANGED: [(&str, &str); 1] = [(
    GATE,
    "2f65307c761a5fd9cb56c71c2090bbf68580f9d4ce6c9b743b40961cc6c4531c",
)];

/// The blocks revision 40 added to `path`: each runs from its first line,
/// found exactly once, up to and not including the next line equal to the
/// second.
fn added(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        GATE => vec![
            (
                r###"# The supply-chain selection is read at the base as every rule is (revision"###,
                r###"# Inputs, all from the environment: NEEDS_JSON (toJSON(needs)), EVENT_NAME,"###,
            ),
            (
                r###"# Revision 40 (spec 140 section 3.4): the supply-chain selection, read from the"###,
                r###"if ! jq -e --arg e "$EVENT_NAME" '.jobs | to_entries | all(.value | has($e))' "$work/policy.json" > /dev/null; then"###,
            ),
        ],
        _ => panic!("revision 40 did not change {path}"),
    }
}

/// Revision 39's body of `path`, from revision 40's `body`.
pub fn before(path: &str, body: &str) -> String {
    let digest = CHANGED
        .iter()
        .find(|(changed, _)| *changed == path)
        .unwrap_or_else(|| panic!("revision 40 did not change {path}"))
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
    assert!(!text.contains("spec 140"), "{path}");
    assert_eq!(digest_bytes(text.as_bytes()), digest, "{path}: revision 39");
    text
}
