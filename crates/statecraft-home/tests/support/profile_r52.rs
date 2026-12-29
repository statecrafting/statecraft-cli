//! Revision 52 of the two templates revision 53 changed (spec 206): what
//! revision 53 wrote is taken out, the two readers it moved go back, and each
//! result is checked against its revision 52 SHA-256, so the fixture returns
//! the original bytes.

use statecraft_environment::digest::digest_bytes;

pub const GATE: &str = "scripts/statecraft/ci-gate.sh";
pub const WORKFLOW: &str = ".github/workflows/statecraft-ci.yml";

/// The templates revision 53 changed and the digests of their revision 52 bodies.
pub const CHANGED: [(&str, &str); 2] = [
    (
        GATE,
        "f1494c1d9408ef4674aeb974dac745e0ff6dcbfce70f5e935b99d0d7d679e6ca",
    ),
    (
        WORKFLOW,
        "87863d1f1e9414b40f4c2fcb0c735243b79bacb4d0737a542cbe2b87f56396cc",
    ),
];

/// What revision 53 added, from the first text up to the second, which stays.
fn added(path: &str) -> &'static [(&'static str, &'static str)] {
    match path {
        GATE => &[
            (
                "# A change to an approved spec's text needs the owner exception by",
                "# A waiver of the coupling check needs the owner exception by",
            ),
            (
                "# Revision 53 (spec 206): approved_text <base> <head>:",
                "for input in NEEDS_JSON EVENT_NAME HEAD_SHA",
            ),
            (
                "# Revision 53 (spec 206): the approved specs whose text",
                "# Revision 38 (spec 133): the specs this candidate moves",
            ),
            (
                "    # Revision 53: so is a change to an approved spec's text.",
                "    # Revision 37 (spec 119): every rule above that required",
            ),
            (
                "# A change to an approved spec's text is named, and needs",
                "# Revision 49: a waiver",
            ),
        ],
        WORKFLOW => &[
            (
                "      approved_text: ${{ steps",
                "      completion: ${{ steps",
            ),
            (
                "          # Revision 53 (spec 206): a change to an approved",
                "          # Revision 38 (spec 133): under the completion policy",
            ),
            (" Revision 53 (spec 206):\n", "\n    if: always()"),
            (
                "needs.governance.outputs.approved_text == 'true' || ",
                "needs.governance.outputs.waiver == 'true'",
            ),
            (
                "          APPROVED_TEXT: ${{",
                "          COMPLETION: ${{ needs",
            ),
            (
                ", approved text ${APPROVED_TEXT}",
                ", completion ${COMPLETION}",
            ),
        ],
        other => panic!("revision 53 changed no {other}"),
    }
}

/// The text of `body` from `from` up to `to`, taken out.
fn taken(body: &mut String, from: &str, to: &str) -> String {
    assert_eq!(body.matches(from).count(), 1, "{from}");
    let start = body.find(from).unwrap();
    let end = start + body[start..].find(to).unwrap_or_else(|| panic!("{to}"));
    body.drain(start..end).collect()
}

/// `now`, the template or a rendering of it, with revision 52's text put back.
pub fn undone(path: &str, now: &str) -> String {
    let mut body = now.to_string();
    for (from, to) in added(path) {
        taken(&mut body, from, to);
    }
    if path == GATE {
        const INPUTS: &str = "for input in NEEDS_JSON EVENT_NAME HEAD_SHA";
        const READERS: &str = "# status_at <commit> <path>: the status its";
        for (from, to, before) in [
            (READERS, INPUTS, "ratification=no\n: > \"$work/ratified\""),
            ("POLICY=.statecraft", INPUTS, "say() {\n"),
        ] {
            let moved = taken(&mut body, from, to);
            let moved = if from == READERS {
                moved.split_once('\n').unwrap().1
            } else {
                &moved
            };
            assert_eq!(body.matches(before).count(), 1, "{before}");
            body = body.replace(before, &format!("{moved}{before}"));
        }
    }
    body
}

/// The registered body of `path` as revision 52 held it, byte for byte.
pub fn before(path: &str, now: &str) -> String {
    let want = CHANGED.iter().find(|(p, _)| *p == path).unwrap().1;
    let body = undone(path, now);
    assert_eq!(digest_bytes(body.as_bytes()), want, "{path}");
    body
}
