//! Revision 42 of the two templates revision 43 changed (spec 144): the
//! registered `gate.sh` and CI workflow with revision 43's additions removed
//! and its one changed line restored, each checked against the SHA-256 of
//! the template as revision 42 held it, so what this returns is revision
//! 42's body byte for byte, not an approximation.

use statecraft_environment::digest::digest_bytes;

const GATE: &str = "scripts/statecraft/gate.sh";
const WORKFLOW: &str = ".github/workflows/statecraft-ci.yml";

/// The templates revision 43 changed, with the digest of each revision 42
/// body.
pub const CHANGED: [(&str, &str); 2] = [
    (
        GATE,
        "02cad7f4c3f2408c4abc5a738ae2f58ce6b3ac638e2ffa02a62766eb08163e52",
    ),
    (
        WORKFLOW,
        "caaa844be1e7ba07c951c741fbdbe8d10a3b9307921fd7fd01b0a3104a01a872",
    ),
];

/// The lines revision 43 changed in `path`: as it has them, and as revision
/// 42 had them.
fn changed(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        GATE => vec![(
            r###"  echo "usage: gate.sh governance|extra|preflight|code|couple|couple-group|base|text|commits|pin" >&2"###,
            r###"  echo "usage: gate.sh governance|preflight|code|couple|couple-group|base|text|commits|pin" >&2"###,
        )],
        _ => Vec::new(),
    }
}

/// The blocks revision 43 added to `path`: each runs from its first line,
/// found exactly once, up to and not including the next line equal to the
/// second.
fn added(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        GATE => vec![
            (
                r###"# Revision 43 (spec 144): the extra governance checks. The entries are read"###,
                r###"case "$MODE" in"###,
            ),
            (r###"  extra)"###, r###"  governance)"###),
        ],
        WORKFLOW => vec![(
            r###"      # Revision 43 (spec 144): the read-only spec-spine checks the project"###,
            r###"      # Revision 4, rule 3: the title and body become the landed commit's"###,
        )],
        _ => panic!("revision 43 did not change {path}"),
    }
}

/// Revision 42's body of `path`, from revision 43's `body`.
pub fn before(path: &str, body: &str) -> String {
    let digest = CHANGED
        .iter()
        .find(|(changed, _)| *changed == path)
        .unwrap_or_else(|| panic!("revision 43 did not change {path}"))
        .1;
    let mut lines: Vec<String> = body.split_inclusive('\n').map(str::to_string).collect();
    let at = |l: &String, want: &str| l.strip_suffix('\n') == Some(want);
    for (now, was) in changed(path) {
        let found: Vec<usize> = (0..lines.len()).filter(|i| at(&lines[*i], now)).collect();
        assert_eq!(found.len(), 1, "{path}: {now}");
        lines[found[0]] = format!("{was}\n");
    }
    for (first, stop) in added(path) {
        let starts: Vec<usize> = (0..lines.len()).filter(|i| at(&lines[*i], first)).collect();
        assert_eq!(starts.len(), 1, "{path}: {first}");
        let end = (starts[0]..lines.len())
            .find(|i| at(&lines[*i], stop))
            .unwrap_or_else(|| panic!("{path}: no `{stop}` after `{first}`"));
        lines.drain(starts[0]..end);
    }
    let text = lines.concat();
    assert!(!text.contains("Revision 43"), "{path}");
    assert_eq!(digest_bytes(text.as_bytes()), digest, "{path}: revision 42");
    text
}
